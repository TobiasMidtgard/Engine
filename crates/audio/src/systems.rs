//! The ECS side: listener, footsteps, world events, weather ambience, reverb zones, and
//! driving the output each frame.

use std::collections::HashMap;

use engine_core::math::{DVec3, Quat, Vec3};
use engine_core::prelude::*;
use engine_render::Camera;
use engine_world::animation::AnimationParams;
use engine_world::physics::{Collider, ContactEvent, ContactPhase, PhysicsQueries, QueryFilter};
use engine_world::{
    AttackEvent, AttackKind, ContactKind, Env, GroundContact, GroundWear, PrecipitationKind,
    ProjectileTrace, SurfaceCell, SurfaceId, WorldImpulse,
};

use crate::ambience::{RainSound, RainTakes, WindSound, WindTakes};
use crate::dsp::{Noise, to_db};
use crate::effects::{ExplosionSound, WhizSound, WhooshSound};
use crate::footstep::{FootstepSound, Step, SurfaceSound};
use crate::hail::{BedStretch, HailSound, SnowSound};
use crate::mixer::{Bus, Clock, Command, VoiceId};
use crate::roof::{RoofKind, RoofRainSound, RunoffSound};
use crate::samples::RecordedSteps;
use crate::thunder;
use crate::{
    Audio, AudioCue, AudioListener, AudioMix, AudioSettings, FootstepSamples, FootstepSurfaces,
    PlayOptions, ReverbZone,
};

pub(crate) fn ensure_output(
    mut audio: ResMut<Audio>,
    config: Res<EngineConfig>,
    settings: Res<AudioSettings>,
) {
    if audio.pending.is_none() {
        return;
    }
    audio.max_voices = settings.max_voices as usize;
    audio.start(config.headless, &settings);
    audio.send(Command::Settings(settings.mixer()));
    if let Ok(path) = std::env::var("ENGINE_RECORD_AUDIO")
        && !path.is_empty()
    {
        let secs = std::env::var("ENGINE_RECORD_AUDIO_SECS")
            .ok()
            .and_then(|s| s.parse().ok())
            .unwrap_or(600.0);
        match audio.start_recording(&path, secs) {
            Ok(()) => engine_core::log::info!("audio: recording to {path}"),
            Err(e) => engine_core::log::warn!("audio: can't record to {path}: {e}"),
        }
    }
}

/// Clock for sounds made by `entity`: its own time scale if it has one.
pub(crate) fn clock_for(entity: Option<Entity>, scales: &Query<&LocalTimeScale>) -> Clock {
    match entity.and_then(|e| scales.get(e).ok()) {
        Some(s) if s.ignore_world_dilation => Clock::Real(s.factor),
        Some(s) => Clock::World(s.factor),
        None => Clock::World(1.0),
    }
}

/// Standard sea-level air: kg/m³ and m/s (15 °C).
const SEA_LEVEL_DENSITY: f32 = 1.225;
const SEA_LEVEL_SPEED_OF_SOUND: f32 = 340.3;

#[allow(clippy::too_many_arguments)]
pub(crate) fn update_listener(
    mut audio: ResMut<Audio>,
    settings: Res<AudioSettings>,
    mix: Res<AudioMix>,
    time: Res<Time>,
    env: Env,
    listeners: Query<(Entity, &GlobalTransform, &AudioListener)>,
    cameras: Query<(Entity, &GlobalTransform, &Camera)>,
    overhead: Query<&crate::town::OverheadListener>,
    mut last: Local<Option<DVec3>>,
) {
    if !audio.is_running() {
        return;
    }
    let pose = listeners
        .iter()
        .max_by_key(|(_, _, l)| l.priority)
        .map(|(e, t, _)| (e, t))
        .or_else(|| {
            cameras
                .iter()
                .filter(|(_, _, c)| c.active)
                .max_by_key(|(_, _, c)| c.order)
                .map(|(e, t, _)| (e, t))
        });
    audio.listener_entity = pose.map(|(e, _)| e);
    let (pos, rot) = pose
        .map(|(e, t)| {
            // A strategy camera hears from partway down its view to the ground.
            let at = match overhead.get(e) {
                Ok(o) => o.ears_at(t.translation()),
                Err(_) => t.translation(),
            };
            (at, t.rotation())
        })
        .unwrap_or((DVec3::ZERO, Quat::IDENTITY));
    let dt = time.real_delta_secs().max(1e-4) as f64;
    // A jump of more than 50 m in one frame is a teleport, not a velocity. A strategy
    // camera's ears don't move through the air: no wind from panning, no Doppler from zooming.
    let overhead_ears = audio.listener_entity.is_some_and(|e| overhead.contains(e));
    let velocity = match *last {
        Some(p) if p.distance(pos) < 50.0 && !overhead_ears => ((pos - p) / dt).as_vec3(),
        _ => Vec3::ZERO,
    };
    *last = Some(pos);
    audio.listener = pos;
    audio.listener_velocity = velocity;
    audio.send(Command::SetListener {
        position: pos,
        right: rot * Vec3::X,
        up: rot * Vec3::Y,
        forward: rot * Vec3::NEG_Z,
        velocity,
    });

    let scale = if time.is_paused() { 0.0 } else { time.scale() };
    let slow = if scale > 0.0 && scale < 1.0 {
        settings.slow_motion_darken.clamp(0.0, 1.0) * (1.0 - scale)
    } else {
        0.0
    };
    audio.send(Command::SetWorldRate {
        rate: settings.world_rate(scale),
        slow_motion: slow,
    });

    // Air: thins out with altitude, differs per planet, none in space.
    let air = env.air(pos);
    let density = if settings.space_is_silent {
        (air.density / SEA_LEVEL_DENSITY).clamp(0.0, 1.0)
    } else {
        1.0
    };
    let speed_scale = if air.density > 0.0 {
        air.speed_of_sound / SEA_LEVEL_SPEED_OF_SOUND
    } else {
        1.0
    };
    audio.speed_of_sound = settings.speed_of_sound * speed_scale;
    // Falling and lying snow swallow the highs.
    let w = &env.weather;
    let mut hush = 0.0;
    if w.is_snowing() {
        hush -= 6.0 * smooth(0.0, 4.0, w.precipitation_mm_h);
    }
    hush -= 3.0 * smooth(0.02, 0.3, env.surface_state(pos).snow_m);
    audio.send(Command::SetMedium {
        density,
        speed_scale,
        hush_db: hush,
    });

    if mix.is_changed() {
        for bus in Bus::ALL {
            audio.send(Command::SetBus {
                bus,
                gain: mix.gain(bus),
                lowpass_hz: 22_000.0,
            });
        }
    }
    if settings.is_changed() {
        audio.max_voices = settings.max_voices as usize;
        audio.send(Command::Settings(settings.mixer()));
        let mut ducking = crate::mixer::Ducking::default();
        if !settings.ducking {
            ducking.depth_db = [0.0; Bus::ALL.len()];
        }
        audio.send(Command::Ducking(ducking));
    }
    audio.start_sample = if audio.is_offline() {
        let start = (time.real_elapsed_secs_f64() - dt).max(0.0);
        Some((start * audio.sample_rate() as f64).round() as u64)
    } else {
        None
    };
}

fn smooth(e0: f32, e1: f32, x: f32) -> f32 {
    let t = ((x - e0) / (e1 - e0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Most footsteps started per frame (a stampede still sounds like one).
const MAX_STEPS_PER_FRAME: usize = 24;

/// A walker's foot doesn't come down again this soon after the last (a sprint is about four
/// steps a second), s: a second step from the same walker closer than this is the same step
/// told twice (two modules each stepping the one body) and is not heard again. Both feet of a
/// landing come in the same frame and are both heard.
pub const MIN_STEP_GAP_S: f64 = 0.15;

/// When each walker's last footstep was heard (world s), to drop the same step told twice.
#[derive(Default)]
pub(crate) struct LastSteps {
    at: HashMap<Entity, f64>,
}

impl LastSteps {
    /// Whether a foot of `walker` coming down at `now` is a new step (and note it if so).
    pub(crate) fn fresh(&mut self, walker: Entity, now: f64) -> bool {
        match self.at.get(&walker) {
            Some(&t) if now > t && now - t < MIN_STEP_GAP_S => false,
            _ => {
                self.at.insert(walker, now);
                if self.at.len() > 512 {
                    self.at.retain(|_, t| now - *t < 2.0);
                }
                true
            }
        }
    }
}

/// A collider nobody gave a surface (the default one) this close to the terrain is taken
/// for ground laid on the ground (a yard, a road, a plinth), m.
pub const UNTAGGED_ON_GROUND_M: f64 = 0.35;

/// The surface a step on `surface` at height `y` is heard on: the contact's own, or the
/// terrain's where the contact has none or lands on an untagged collider lying on the terrain
/// (so a village yard sounds like its earth, not like a generic thud).
pub fn heard_surface(
    surface: Option<SurfaceId>,
    y: f64,
    ground: impl FnOnce() -> Option<engine_world::GroundSample>,
) -> SurfaceId {
    match surface {
        Some(id) if id != SurfaceId::DEFAULT => id,
        Some(id) => ground()
            .filter(|g| (y - g.height).abs() < UNTAGGED_ON_GROUND_M)
            .map_or(id, |g| g.surface),
        None => ground().map(|g| g.surface).unwrap_or_default(),
    }
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn play_footsteps(
    mut contacts: MessageReader<GroundContact>,
    mut audio: ResMut<Audio>,
    env: Env,
    surfaces: Res<FootstepSurfaces>,
    mut samples: ResMut<FootstepSamples>,
    settings: Res<AudioSettings>,
    scales: Query<&LocalTimeScale>,
    animated: Query<&AnimationParams>,
    switches: Query<&RecordedSteps>,
    wear: Option<Res<GroundWear>>,
    time: Res<Time>,
    mut last: Local<LastSteps>,
    mut cues: MessageWriter<AudioCue>,
    physics: Option<Res<PhysicsQueries>>,
    mut recordings: ResMut<crate::recordings::Recordings>,
) {
    if !audio.is_running() {
        contacts.clear();
        return;
    }
    let max = settings.footstep_distance_m;
    let now = time.elapsed_secs_f64();
    let mut played = 0;
    for c in contacts.read() {
        if played >= MAX_STEPS_PER_FRAME || c.position.distance(audio.listener) > max as f64 {
            continue;
        }
        if c.kind == ContactKind::Foot
            && let Some(walker) = c.entity
            && !last.fresh(walker, now)
        {
            continue;
        }
        let id = heard_surface(c.surface, c.position.y, || env.ground(c.position));
        let material = env.material(id);
        let cell = env.surface_state(c.position);
        let temperature = env.temperature(c.position);
        let wading = env
            .water(c.position)
            .map(|w| (w.surface_height - c.position.y) as f32)
            .filter(|d| *d > 0.0)
            .unwrap_or(0.0)
            .min(1.5);
        let dry = surfaces.get(material);
        // A worn path turns the ground's sound toward bare earth (mud when wet) or packed
        // snow; the ground's state then changes that as it would the ground's own.
        let worn = surfaces.worn_path(
            material,
            wear.as_ref().map_or(0.0, |w| w.wear(c.position)),
            &cell,
        );
        let sound = worn.apply(&dry).with_state(
            &cell,
            worn.absorbency(material.absorbency),
            temperature,
            wading,
            &worn.snow,
        );
        // A contact that leaves its speed out (an animation clip's footstep) goes at the pace
        // its walker's animation says, so a stride sounds like a stride.
        let speed = match c.entity.and_then(|e| animated.get(e).ok()) {
            Some(params) if c.speed <= 0.0 => params.get("speed").max(0.0),
            _ => c.speed,
        };
        let step = Step::from_contact(sound, c.kind, c.load_kg, speed, audio.next_seed())
            .by(c.entity.map_or(0, |e| e.to_bits()));
        let fs = audio.sample_rate();
        let opts = PlayOptions::at(c.position)
            .range(1.5, max)
            .clock(clock_for(c.entity, &scales))
            .source(c.entity)
            .reverb(0.35);
        // Takes unless they are off, or off for this walker.
        let takes = settings.recorded_footsteps
            && c.entity
                .and_then(|e| switches.get(e).ok())
                .is_none_or(|s| s.enabled);
        let recorded = if takes {
            let wait = audio.is_offline();
            samples.recorded(
                &material.name,
                &dry,
                &worn,
                &cell,
                wading,
                &surfaces,
                &step,
                fs,
                wait,
            )
        } else {
            None
        };
        let sound = match &recorded {
            Some((synth, take)) => FootstepSound::with_sample(fs, synth, take),
            None => FootstepSound::new(fs, &step),
        };
        let voice = audio.play(sound, opts.clone());
        if !voice.is_none() {
            played += 1;
            cues.write(AudioCue {
                voice,
                position: Some(c.position),
                name: format!("footstep.{}", material.name),
                loudness: (step.intensity * 0.4).min(1.0),
            });
        }
        // Timber over air: the boards boom and may creak.
        if settings.hollow_boards
            && matches!(
                c.kind,
                ContactKind::Foot | ContactKind::Paw | ContactKind::Hoof | ContactKind::Body
            )
            && wading <= 0.0
            && crate::hollow::timber(&material.name)
            && let Some(physics) = physics.as_deref()
            && let Some(under) = crate::hollow::underfoot(physics, &env, c.position, c.entity)
            && under.gap_m >= crate::hollow::HOLLOW_FROM_M
        {
            let load = if c.load_kg > 0.0 {
                c.load_kg / 75.0
            } else {
                1.0
            };
            // Heel to toe: quicker the faster the walk.
            let roll = (0.2 - 0.03 * speed).clamp(0.07, 0.2);
            let boards = crate::hollow::HollowStep::new(
                fs,
                &under,
                step.intensity,
                load,
                roll,
                audio.next_seed(),
            )
            .recorded(&mut recordings, audio.is_offline());
            let name = if boards.creaks() {
                "boards.creak"
            } else {
                "boards"
            };
            let voice = audio.play(boards, opts);
            if !voice.is_none() {
                cues.write(AudioCue {
                    voice,
                    position: Some(c.position),
                    name: name.into(),
                    loudness: (0.3 * under.hollow()).min(1.0),
                });
            }
        }
    }
}

/// Material sound of a collider's surface (default when it has no collider).
fn collider_sound(
    e: Entity,
    colliders: &Query<&Collider>,
    env: &Env,
    surfaces: &FootstepSurfaces,
) -> (SurfaceSound, String) {
    let id = colliders.get(e).map(|c| c.surface).unwrap_or_default();
    let m = env.material(id);
    (surfaces.get(m), m.name.clone())
}

#[derive(Default)]
pub(crate) struct ImpactMemory {
    last: HashMap<(Entity, Entity), f64>,
    /// Blasts waiting a frame to know whether a spell's impact cue is beside them
    /// (`collapsing.rs`).
    blasts: Vec<WorldImpulse>,
    /// Where spells' impact cues landed, and how many frames ago.
    spell_hits: Vec<(DVec3, u8)>,
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub(crate) fn play_world_events(
    mut audio: ResMut<Audio>,
    mut impulses: MessageReader<WorldImpulse>,
    mut traces: MessageReader<ProjectileTrace>,
    mut attacks: MessageReader<AttackEvent>,
    mut contacts: MessageReader<ContactEvent>,
    (mut stories, mut noises, settings, mut spell_cues, mut recordings): (
        MessageReader<engine_world::StoryEvent>,
        MessageReader<engine_world::NoiseEvent>,
        Res<crate::AudioSettings>,
        MessageReader<engine_world::SpellCue>,
        ResMut<crate::recordings::Recordings>,
    ),
    transforms: Query<&GlobalTransform>,
    windows: Query<(), With<engine_world::AttackWindow>>,
    colliders: Query<&Collider>,
    scales: Query<&LocalTimeScale>,
    env: Env,
    surfaces: Res<FootstepSurfaces>,
    time: Res<Time>,
    strikes: Res<thunder::Strikes>,
    mut cues: MessageWriter<AudioCue>,
    mut memory: Local<ImpactMemory>,
) {
    if !audio.is_running() {
        impulses.clear();
        traces.clear();
        attacks.clear();
        contacts.clear();
        return;
    }
    let fs = audio.sample_rate();
    let listener = audio.listener;

    // A flour sack's dust flashing is a fireball's whoomph, not a bang (`blaze.rs`); a blow of
    // power is the ground struck, not a bang (`mighty.rs`).
    let mut dust: Vec<Entity> = Vec::new();
    let mut mighty: Vec<Entity> = Vec::new();
    for s in stories.read() {
        match s.kind.as_str() {
            "flour_flash" => dust.extend(s.target),
            "power_seen" => mighty.extend(s.actor),
            _ => {}
        }
    }
    let noises: Vec<engine_world::NoiseEvent> = noises.read().copied().collect();
    // Spells' impacts: an impulse beside one is the spell's, voiced by `spells.rs`.
    memory.spell_hits.retain_mut(|h| {
        h.1 += 1;
        h.1 <= 2
    });
    for c in spell_cues.read() {
        if let engine_world::SpellCue::Impact { at, .. } = c {
            memory.spell_hits.push((*at, 0));
        }
    }
    // Last frame's blasts, now that any impact cue beside them has come.
    let waited = std::mem::take(&mut memory.blasts);
    let mut bangs: Vec<WorldImpulse> = waited
        .into_iter()
        .filter(|i| {
            !settings.blasts_by_kind || !crate::collapsing::near_a_cue(i.center, &memory.spell_hits)
        })
        .collect();
    // Explosions and other blasts.
    for i in impulses.read() {
        if i.source
            .is_some_and(|s| dust.contains(&s) || (settings.power_blows && mighty.contains(&s)))
        {
            continue;
        }
        // Nor is a Felt swing's push of air, or a tree landing (`felled.rs`).
        if (settings.power_blows && crate::mighty::is_felt(i, &noises))
            || (settings.felled_trees && crate::felled::is_tree_landing(i, &noises))
        {
            continue;
        }
        // A structure giving way is heard as itself.
        if let Some(size) = crate::collapsing::collapse_size(i, &noises)
            && settings.blasts_by_kind
        {
            let seed = audio.next_seed();
            let wait = audio.is_offline();
            let voice = audio.play(
                crate::collapsing::giving_way_sound(fs, seed, size, &mut recordings, wait),
                PlayOptions::at(i.center)
                    .range(4.0 + 3.0 * size, 600.0)
                    .gain_db(2.0)
                    .reverb(0.5),
            );
            if !voice.is_none() {
                cues.write(AudioCue {
                    voice,
                    position: Some(i.center),
                    name: "collapse.giving_way".into(),
                    loudness: 0.8,
                });
            }
            continue;
        }
        let energy = i.energy_j.max(i.strength * i.strength * 2_000.0);
        // A lightning strike's blast is already in its thunder.
        if energy < 5e4 || strikes.is_strike(i.center) {
            continue;
        }
        if settings.blasts_by_kind && crate::collapsing::near_a_cue(i.center, &memory.spell_hits) {
            continue;
        }
        memory.blasts.push(*i);
    }
    for i in bangs.drain(..) {
        let energy = i.energy_j.max(i.strength * i.strength * 2_000.0);
        let seed = audio.next_seed();
        let voice = audio.play(
            ExplosionSound::new(fs, energy, seed),
            PlayOptions::at(i.center)
                .range(6.0 + i.radius, 6_000.0)
                .reverb(0.6),
        );
        if !voice.is_none() {
            cues.write(AudioCue {
                voice,
                position: Some(i.center),
                name: "explosion".into(),
                loudness: 1.0,
            });
        }
    }

    // Bullets, arrows and bolts passing close by.
    for t in traces.read() {
        let seg = t.to - t.from;
        let len2 = seg.length_squared();
        if len2 < 1e-6 || t.from.distance(listener) < 3.0 {
            continue;
        }
        let k = ((listener - t.from).dot(seg) / len2).clamp(0.0, 1.0);
        let closest = t.from + seg * k;
        let miss = closest.distance(listener) as f32;
        if miss > 10.0 || k <= 0.0 || k >= 1.0 {
            continue;
        }
        let seed = audio.next_seed();
        let voice = audio.play(
            WhizSound::new(fs, t.speed, miss, seed),
            PlayOptions::at(closest)
                .range(1.0, 30.0)
                .no_propagation_delay()
                .reverb(0.1),
        );
        if !voice.is_none() {
            cues.write(AudioCue {
                voice,
                position: Some(closest),
                name: "whiz".into(),
                loudness: 0.5,
            });
        }
    }

    // Swings, spells and dashes.
    for a in attacks.read() {
        let (secs, strength) = match a.kind {
            AttackKind::Melee => (a.windup_secs.clamp(0.12, 0.45) + 0.08, 1.0),
            AttackKind::Dash => (0.4, 1.8),
            AttackKind::Spell => (0.5, 0.7),
            AttackKind::Ranged => continue,
        };
        // Fighters the animation module drives get their swing from the strike itself.
        if a.kind == AttackKind::Melee && windows.contains(a.attacker) {
            continue;
        }
        let Ok(t) = transforms.get(a.attacker) else {
            continue;
        };
        let seed = audio.next_seed();
        let voice = audio.play(
            WhooshSound::new(fs, secs, strength, seed),
            PlayOptions::at(t.translation())
                .range(1.5, 40.0)
                .clock(clock_for(Some(a.attacker), &scales))
                .follow(a.attacker),
        );
        if !voice.is_none() {
            cues.write(AudioCue {
                voice,
                position: Some(t.translation()),
                name: format!("whoosh.{:?}", a.kind).to_lowercase(),
                loudness: 0.4 * strength,
            });
        }
    }

    // Physics impacts: what hit what, how hard.
    let now = time.elapsed_secs_f64();
    let mut played = 0;
    for c in contacts.read() {
        if c.phase != ContactPhase::Started || c.sensor || c.impulse < 2.0 || played >= 8 {
            continue;
        }
        if c.point.distance(listener) > 80.0 {
            continue;
        }
        let key = if c.a < c.b { (c.a, c.b) } else { (c.b, c.a) };
        if memory.last.get(&key).is_some_and(|t| now - t < 0.08) {
            continue;
        }
        memory.last.insert(key, now);
        let (sa, na) = collider_sound(c.a, &colliders, &env, &surfaces);
        let (sb, nb) = collider_sound(c.b, &colliders, &env, &surfaces);
        let sound = sa.blend(&sb, 0.5);
        let strength = (c.impulse / 40.0).sqrt().clamp(0.1, 3.0);
        let step = Step::impact(sound, strength, audio.next_seed());
        let voice = audio.play(
            FootstepSound::new(fs, &step),
            PlayOptions::at(c.point).range(1.5, 80.0).reverb(0.4),
        );
        if !voice.is_none() {
            played += 1;
            let name = if na == nb { na } else { format!("{na}+{nb}") };
            cues.write(AudioCue {
                voice,
                position: Some(c.point),
                name: format!("impact.{name}"),
                loudness: (strength * 0.4).min(1.0),
            });
        }
    }
    if memory.last.len() > 512 {
        memory.last.retain(|_, t| now - *t < 1.0);
    }
}

#[derive(Default)]
pub(crate) struct AmbienceState {
    rain: VoiceId,
    wind: VoiceId,
    next_thunder: f32,
    rng: Option<Noise>,
    /// The roof drumming overhead, and what it is made of.
    roof: VoiceId,
    roof_kind: Option<RoofKind>,
    /// Water off the eaves at the doors and windows of the room the listener is in.
    runoff: Vec<(Entity, VoiceId)>,
    next_runoff_scan: f64,
    /// Hail around you and its recorded bed; snow driven by the wind and its bed; the roof's
    /// recorded hail (and which recording it is).
    hail: VoiceId,
    hail_bed: VoiceId,
    sleet_bed: VoiceId,
    snow: VoiceId,
    snow_bed: VoiceId,
    roof_bed: VoiceId,
    roof_bed_path: &'static str,
    /// Whether the rain and the roof play their recordings (until they have loaded, the
    /// modelled ones play alone, and are swapped for recorded ones once they load).
    rain_recorded: bool,
    roof_recorded: bool,
    next_takes_check: f64,
    next_roof_check: f64,
    wind_recorded: bool,
    next_wind_check: f64,
}

/// A recorded bed kept playing at `level` (started once its recording has loaded, stopped at
/// level 0): the first of `beds`, or the one `seed` picks.
pub(crate) fn keep_bed(
    audio: &mut Audio,
    recordings: &mut crate::recordings::Recordings,
    id: &mut VoiceId,
    beds: &[BedStretch],
    level: f32,
    outdoors: bool,
) -> Option<&'static str> {
    if level <= 0.0 || beds.is_empty() {
        if !id.is_none() {
            audio.stop(*id, 2.5);
            *id = VoiceId::NONE;
        }
        return None;
    }
    if !audio.is_playing(*id) {
        let seed = audio.next_seed();
        let b = &beds[seed as usize % beds.len()];
        let rec = if audio.is_offline() {
            recordings.wait(b.path, 5.0)
        } else {
            recordings.loaded(b.path)
        };
        let Some(rec) = rec else {
            recordings.get(b.path);
            return None;
        };
        let fs = audio.sample_rate();
        let bed = crate::hail::Bed::new(&rec, b.from, b.to, b.rms, fs, seed)?;
        let mut o = PlayOptions::ambience().fade_in(2.0);
        if outdoors {
            o = o.outdoors();
        }
        *id = audio.play(bed, o);
        audio.set_param(*id, "level", level);
        return Some(b.path);
    }
    audio.set_param(*id, "level", level);
    None
}

/// Eaves farther than this from the listener aren't heard pouring, meters.
const RUNOFF_RANGE_M: f64 = 25.0;
/// Doors and windows heard pouring at once.
const RUNOFF_VOICES: usize = 2;

/// What rain on a roof of `material` sounds like.
fn roof_kind(material: &engine_world::SurfaceMaterial, s: &SurfaceSound) -> RoofKind {
    let name = material.name.to_ascii_lowercase();
    if ["thatch", "straw", "reed"].iter().any(|k| name.contains(k)) {
        RoofKind::Thatch
    } else if s.ring > 0.5 || name.contains("tin") || name.contains("metal") {
        RoofKind::Metal
    } else if s.hollow > 0.5
        || ["wood", "plank", "shingle"]
            .iter()
            .any(|k| name.contains(k))
    {
        RoofKind::Wood
    } else if s.click > 0.5 {
        RoofKind::Tile
    } else {
        RoofKind::Thatch
    }
}

/// What rain falling on this spot sounds like: 0 soft, 1 hard, 2 water, 3 metal.
fn rain_class(s: &SurfaceSound, cell: &SurfaceCell) -> usize {
    if cell.puddle_m > 0.004 || s.splash > 0.5 {
        2
    } else if s.ring > 0.5 {
        3
    } else if s.click > 0.5 || s.hollow > 0.5 {
        1
    } else {
        0
    }
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn weather_ambience(
    mut audio: ResMut<Audio>,
    settings: Res<AudioSettings>,
    env: Env,
    physics: Res<PhysicsQueries>,
    surfaces: Res<FootstepSurfaces>,
    time: Res<Time>,
    strikes: Res<thunder::Strikes>,
    indoors: Option<Res<engine_world::Indoors>>,
    canopy: Res<crate::woods::Canopy>,
    mut recordings: ResMut<crate::recordings::Recordings>,
    mut cues: MessageWriter<AudioCue>,
    mut state: Local<AmbienceState>,
) {
    if !audio.is_running() {
        return;
    }
    let state = &mut *state;
    if !settings.weather_ambience {
        let runoff = state.runoff.drain(..).map(|(_, id)| id);
        let more = [
            std::mem::take(&mut state.hail),
            std::mem::take(&mut state.hail_bed),
            std::mem::take(&mut state.sleet_bed),
            std::mem::take(&mut state.snow),
            std::mem::take(&mut state.snow_bed),
            std::mem::take(&mut state.roof_bed),
        ];
        for id in [state.rain, state.wind, state.roof]
            .into_iter()
            .chain(runoff)
            .chain(more)
        {
            if !id.is_none() {
                audio.stop(id, 1.0);
            }
        }
        state.rain = VoiceId::NONE;
        state.wind = VoiceId::NONE;
        state.roof = VoiceId::NONE;
        return;
    }
    let fs = audio.sample_rate();
    let p = audio.listener;
    let w = env.weather.clone();
    let up = env.up(p);
    let roof = physics.raycast(p, up, 40.0, &QueryFilter::default());

    // Rain (and sleet), and hail.
    let rain = if w.is_raining() {
        w.precipitation_mm_h
    } else {
        0.0
    };
    let hail = if w.precipitation_kind == PrecipitationKind::Hail {
        w.precipitation_mm_h
    } else {
        0.0
    };
    let sleet = if w.precipitation_kind == PrecipitationKind::Sleet {
        1.0
    } else {
        0.0
    };
    let indoors = indoors.as_deref();
    let room = indoors.and_then(|i| i.room_at(p)).filter(|r| r.indoor);
    if rain > 0.02 || hail > 0.02 {
        let (id, falls) = if hail > 0.02 {
            if !state.rain.is_none() {
                audio.stop(state.rain, 3.0);
                state.rain = VoiceId::NONE;
            }
            if !audio.is_playing(state.hail) {
                let seed = audio.next_seed();
                state.hail = audio.play(
                    HailSound::new(fs, seed),
                    PlayOptions::ambience().outdoors().fade_in(2.0),
                );
            }
            (state.hail, hail)
        } else {
            if !state.hail.is_none() {
                audio.stop(state.hail, 3.0);
                state.hail = VoiceId::NONE;
            }
            let now = time.real_elapsed_secs_f64();
            let check = !state.rain_recorded && now >= state.next_takes_check;
            let takes = if !audio.is_playing(state.rain) || check {
                state.next_takes_check = now + 1.0;
                Some(RainTakes::gather(&mut recordings, audio.is_offline()))
            } else {
                None
            };
            // The recordings have loaded since the rain began: cross-fade to them.
            if let Some(t) = &takes
                && check
                && t.is_complete()
                && audio.is_playing(state.rain)
            {
                audio.stop(state.rain, 2.0);
                state.rain = VoiceId::NONE;
            }
            if !audio.is_playing(state.rain)
                && let Some(t) = takes
            {
                let seed = audio.next_seed();
                let sound = RainSound::new(fs, seed).with_takes(t, seed);
                state.rain_recorded = sound.is_recorded();
                state.rain = audio.play(sound, PlayOptions::ambience().outdoors().fade_in(2.0));
            }
            audio.set_param(state.rain, "slush", sleet);
            (state.rain, rain)
        };
        // The rain around you, on what it falls on (not the floors of houses).
        let mut mix = [0.0f32; 4];
        let mut open = 0.0;
        for dz in [-6.0, 0.0, 6.0] {
            for dx in [-6.0, 0.0, 6.0] {
                let q = p + DVec3::new(dx, 0.0, dz);
                if indoors.is_some_and(|i| i.sheltered(q)) {
                    continue;
                }
                let id = env.ground(q).map(|g| g.surface).unwrap_or_default();
                let s = surfaces.get(env.material(id));
                let water = env
                    .water(q)
                    .is_some_and(|w| w.surface_height > q.y - 50.0 && w.depth > 0.05);
                let class = if water {
                    2
                } else {
                    rain_class(&s, &env.surface_state(q))
                };
                mix[class] += 1.0;
                open += 1.0;
            }
        }
        if open == 0.0 {
            mix[1] = 1.0;
        }
        // Under a porch roof the rain falls a step away instead of on you.
        let porch = roof.is_some() && room.is_none();
        // Under trees the crowns catch much of it (heard as patter and drips in `woods`).
        let caught = 1.0 - canopy.interception;
        let falling = falls * caught * if porch { 0.75 } else { 1.0 };
        audio.set_param(id, "intensity", falling);
        let total = mix.iter().sum::<f32>().max(1.0);
        for (i, name) in ["soft", "hard", "water", "metal"].into_iter().enumerate() {
            audio.set_param(id, name, mix[i] / total);
        }
        // Recorded hail under the stones.
        let level = if hail > 0.02 {
            crate::hail::hail_bed_level(falling)
        } else {
            0.0
        };
        keep_bed(
            &mut audio,
            &mut recordings,
            &mut state.hail_bed,
            crate::hail::HAIL_BEDS,
            level,
            true,
        );
        let level = if hail <= 0.02 && sleet > 0.0 {
            crate::hail::sleet_bed_level(falling) * sleet
        } else {
            0.0
        };
        keep_bed(
            &mut audio,
            &mut recordings,
            &mut state.sleet_bed,
            crate::hail::SLEET_BEDS,
            level,
            true,
        );
    } else {
        for id in [&mut state.rain, &mut state.hail] {
            if !id.is_none() {
                audio.stop(*id, 3.0);
                *id = VoiceId::NONE;
            }
        }
        keep_bed(
            &mut audio,
            &mut recordings,
            &mut state.hail_bed,
            crate::hail::HAIL_BEDS,
            0.0,
            true,
        );
        keep_bed(
            &mut audio,
            &mut recordings,
            &mut state.sleet_bed,
            crate::hail::SLEET_BEDS,
            0.0,
            true,
        );
    }

    // The roof over you drumming: what it's made of, how high it is.
    let over = match (roof, room) {
        (Some(hit), _) if hit.distance < 25.0 => {
            let material = env.material(hit.surface);
            let s = surfaces.get(material);
            Some((roof_kind(material, &s), hit.distance))
        }
        // A room with no roof collider over this spot: a plain wooden one.
        (_, Some(_)) => Some((RoofKind::Wood, 3.0)),
        _ => None,
    };
    let on_roof = rain.max(hail);
    match over {
        Some((kind, height)) if on_roof > 0.02 => {
            let now = time.real_elapsed_secs_f64();
            let fresh = state.roof_kind != Some(kind) || !audio.is_playing(state.roof);
            let held = if fresh || (!state.roof_recorded && now >= state.next_roof_check) {
                state.next_roof_check = now + 1.0;
                let h = crate::roof::roof_takes(&mut recordings, audio.is_offline(), kind);
                // Unchanged and still modelled: wait for the recording to load.
                let unchanged = state.roof_kind == Some(kind) && audio.is_playing(state.roof);
                (!unchanged || !h.is_empty()).then_some(h)
            } else {
                None
            };
            if let Some(held) = held {
                if !state.roof.is_none() {
                    audio.stop(state.roof, 1.0);
                }
                let seed = audio.next_seed();
                let sound = RoofRainSound::new(fs, kind, seed).with_bed(held, seed);
                state.roof_recorded = sound.is_recorded();
                state.roof = audio.play(sound, PlayOptions::ambience().fade_in(1.0));
                state.roof_kind = Some(kind);
            }
            audio.set_param(state.roof, "intensity", on_roof);
            audio.set_param(state.roof, "height", height);
            audio.set_param(state.roof, "hail", if hail > 0.02 { 1.0 } else { 0.0 });
            // Recorded hail drumming on the roof (tin, or tiles and boards).
            let beds = if kind == RoofKind::Metal {
                crate::hail::METAL_HAIL_BEDS
            } else {
                crate::hail::ROOF_HAIL_BEDS
            };
            let level = if hail > 0.02 && kind != RoofKind::Thatch {
                0.9 * crate::hail::hail_bed_level(hail) * RoofRainSound::height_gain(height)
            } else {
                0.0
            };
            // A different roof: its own recording.
            if beds.first().is_some_and(|b| b.path != state.roof_bed_path)
                && !state.roof_bed.is_none()
                && !beds.iter().any(|b| b.path == state.roof_bed_path)
            {
                audio.stop(state.roof_bed, 1.0);
                state.roof_bed = VoiceId::NONE;
            }
            if let Some(path) = keep_bed(
                &mut audio,
                &mut recordings,
                &mut state.roof_bed,
                beds,
                level,
                false,
            ) {
                state.roof_bed_path = path;
            }
        }
        _ => {
            if !state.roof.is_none() {
                audio.stop(state.roof, 1.5);
                state.roof = VoiceId::NONE;
                state.roof_kind = None;
            }
            keep_bed(
                &mut audio,
                &mut recordings,
                &mut state.roof_bed,
                crate::hail::ROOF_HAIL_BEDS,
                0.0,
                false,
            );
        }
    }

    // Water off the eaves at this room's doors and windows to the outside.
    let now = time.real_elapsed_secs_f64();
    if now >= state.next_runoff_scan {
        state.next_runoff_scan = now + 0.5;
        let mut want: Vec<(Entity, DVec3, f64)> = Vec::new();
        if let (Some(i), Some(r)) = (indoors, room)
            && rain > 0.05
        {
            for portal in i.portals_of(&r.name) {
                let pt = &portal.portal;
                if !(pt.front.is_empty() || pt.back.is_empty()) {
                    continue;
                }
                let out = if pt.front.is_empty() { 1.0 } else { -1.0 };
                let down = portal.axis_y.as_dvec3();
                let at = portal.center + portal.normal.as_dvec3() * (0.5 * out)
                    - down * (pt.half_size.y as f64 - 0.05);
                let d = at.distance(p);
                if d < RUNOFF_RANGE_M {
                    want.push((portal.entity, at, d));
                }
            }
        }
        want.sort_by(|a, b| a.2.total_cmp(&b.2));
        want.truncate(RUNOFF_VOICES);
        state.runoff.retain(|(e, id)| {
            let keep = want.iter().any(|w| w.0 == *e) && audio.is_playing(*id);
            if !keep {
                audio.stop(*id, 1.5);
            }
            keep
        });
        for (e, at, _) in want {
            let id = match state.runoff.iter().find(|r| r.0 == e) {
                Some(&(_, id)) => id,
                None => {
                    let seed = audio.next_seed();
                    let held = crate::roof::runoff_takes(&mut recordings, audio.is_offline());
                    let id = audio.play(
                        RunoffSound::new(fs, seed).with_bed(held, seed),
                        PlayOptions::at(at)
                            .bus(Bus::Ambience)
                            .range(1.0, RUNOFF_RANGE_M as f32 + 5.0)
                            .reverb(0.2)
                            .fade_in(1.5),
                    );
                    if id.is_none() {
                        continue;
                    }
                    state.runoff.push((e, id));
                    id
                }
            };
            audio.set_param(id, "flow", rain);
        }
    }

    // Wind: the air moving past the ears (wind minus your own motion).
    let air = env.wind(p) - audio.listener_velocity;
    let speed = air.length() * if roof.is_some() { 0.5 } else { 1.0 };
    // The world's wind, for the recorded wind (your own running raises no gale).
    let blowing = env.wind(p).length() * if roof.is_some() { 0.7 } else { 1.0 };
    let now = time.real_elapsed_secs_f64();
    if speed > 0.3 || blowing > 0.8 {
        let check = !state.wind_recorded && now >= state.next_wind_check;
        let takes = if !audio.is_playing(state.wind) || check {
            state.next_wind_check = now + 1.0;
            Some(WindTakes::gather(&mut recordings, audio.is_offline()))
        } else {
            None
        };
        // The recordings have loaded since the wind got up: cross-fade to them.
        if let Some(t) = &takes
            && check
            && t.is_complete()
            && audio.is_playing(state.wind)
        {
            audio.stop(state.wind, 2.0);
            state.wind = VoiceId::NONE;
        }
        if !audio.is_playing(state.wind)
            && let Some(t) = takes
        {
            let seed = audio.next_seed();
            let sound = WindSound::new(fs, seed).with_takes(t, seed);
            state.wind_recorded = sound.is_recorded();
            state.wind = audio.play(sound, PlayOptions::ambience().outdoors().fade_in(1.5));
        }
        audio.set_param(state.wind, "speed", speed);
        audio.set_param(state.wind, "wind", blowing);
    } else if !state.wind.is_none() {
        audio.stop(state.wind, 2.0);
        state.wind = VoiceId::NONE;
    }

    // Snow: still, it only muffles (the mixer); driven by the wind, it hisses and rattles.
    let snow = if w.is_snowing() {
        w.precipitation_mm_h
    } else {
        0.0
    };
    // In the open air: a roof over you keeps it off.
    let open_air = roof.is_none() && room.is_none();
    let snow_wind = air.length();
    if snow > 0.02 && open_air {
        if !audio.is_playing(state.snow) {
            let seed = audio.next_seed();
            state.snow = audio.play(
                SnowSound::new(fs, seed),
                PlayOptions::ambience().outdoors().fade_in(2.0),
            );
        }
        audio.set_param(state.snow, "snow", snow);
        audio.set_param(state.snow, "wind", snow_wind);
    } else if !state.snow.is_none() {
        audio.stop(state.snow, 2.5);
        state.snow = VoiceId::NONE;
    }
    let drive = if open_air {
        SnowSound::drive(snow, snow_wind)
    } else {
        0.0
    };
    keep_bed(
        &mut audio,
        &mut recordings,
        &mut state.snow_bed,
        crate::hail::BLIZZARD_BEDS,
        crate::hail::blizzard_bed_level(drive),
        true,
    );

    // Thunder, made up while the weather doesn't send its own lightning strikes.
    if w.storm > 0.02 && !strikes.weather_has_lightning(time.real_elapsed_secs_f64()) {
        let seed = audio.next_seed();
        let rng = state.rng.get_or_insert_with(|| Noise::new(seed));
        state.next_thunder -= time.delta_secs();
        if state.next_thunder <= 0.0 {
            let next = rng.exp_interval(w.storm / 18.0).min(120.0);
            let seed = rng.next_u32() as u64;
            state.next_thunder = next;
            let ground = env.ground(p).map(|g| g.height).unwrap_or(p.y - 1.7);
            let (channel, current) = thunder::random_strike(p, ground, up, 300.0, 8_000.0, seed);
            let speed = audio.speed_of_sound();
            let rec = &mut recordings;
            if let Some(cue) =
                thunder::play_thunder(&mut audio, rec, &channel, current, speed, seed)
            {
                cues.write(cue);
            }
        }
    }
}

#[derive(Default)]
pub(crate) struct ReverbState {
    sent: Option<(f32, f32, f32)>,
    indoors_sent: f32,
}

/// The room reverb where the listener stands: a [`ReverbZone`] around them, else the room
/// they are in ([`engine_world::Indoors`], from its RT60), else the open air. Also tells the
/// mixer how shut in they are, so the rain outside comes through the walls.
pub(crate) fn reverb_zones(
    audio: Res<Audio>,
    zones: Query<(&GlobalTransform, &ReverbZone)>,
    indoors: Option<Res<engine_world::Indoors>>,
    mut state: Local<ReverbState>,
) {
    if !audio.is_running() {
        return;
    }
    // Outdoors: a hint of early reflections from the ground and surroundings.
    let outdoor = (0.3f32, 0.6f32, 0.06f32);
    let p = audio.listener;
    let mut best: Option<(f32, &ReverbZone)> = None;
    for (t, z) in &zones {
        let local = t.rotation().inverse() * (p - t.translation()).as_vec3();
        let margin = (z.half_extents - local.abs()).min_element();
        if margin <= 0.0 {
            continue;
        }
        let w = smooth(0.0, z.fade_m.max(0.01), margin);
        if best.is_none_or(|(bw, _)| w > bw) {
            best = Some((w, z));
        }
    }
    let room = indoors
        .as_deref()
        .and_then(|i| i.room_at(p))
        .map(|r| crate::rooms::reverb_for_rt60(r.reverb_s));
    let base = room.unwrap_or(outdoor);
    let target = match best {
        Some((w, z)) => (
            base.0 + (z.room - base.0) * w,
            base.1 + (z.damping - base.1) * w,
            base.2 + (z.wet - base.2) * w,
        ),
        None => base,
    };
    let shut_in = indoors
        .as_deref()
        .map(|i| crate::rooms::indoors_amount(i, p))
        .unwrap_or(0.0);
    if (shut_in - state.indoors_sent).abs() > 0.01 {
        audio.send(Command::SetIndoors { amount: shut_in });
        state.indoors_sent = shut_in;
    }
    let changed = state.sent.is_none_or(|s| {
        (s.0 - target.0).abs() > 0.005
            || (s.1 - target.1).abs() > 0.005
            || (s.2 - target.2).abs() > 0.002
    });
    if changed {
        audio.send(Command::SetReverb {
            room: target.0,
            damping: target.1,
            wet: target.2,
        });
        state.sent = Some(target);
    }
}

pub(crate) fn follow_emitters(
    mut audio: ResMut<Audio>,
    transforms: Query<&GlobalTransform>,
    time: Res<Time>,
    mut scratch: Local<Vec<(VoiceId, DVec3, Vec3)>>,
) {
    let dt = time.real_delta_secs().max(1e-4) as f64;
    scratch.clear();
    for (id, e, last) in audio.followers() {
        if let Ok(t) = transforms.get(e) {
            let p = t.translation();
            let v = last
                .filter(|l| l.distance(p) < 50.0)
                .map(|l| ((p - l) / dt).as_vec3())
                .unwrap_or(Vec3::ZERO);
            scratch.push((id, p, v));
        }
    }
    for &(id, p, v) in scratch.iter() {
        audio.set_position(id, p, v);
        audio.set_last(id, p);
    }
}

/// The world moved to a new frame: take the ears and every sound along.
pub(crate) fn shift_world(
    mut audio: ResMut<Audio>,
    mut shifts: MessageReader<engine_world::WorldShift>,
) {
    let mut total: Option<engine_world::WorldShift> = None;
    for s in shifts.read() {
        total = Some(total.map_or(*s, |t| t.then(s)));
    }
    if let Some(shift) = total {
        audio.shift_world(&shift);
    }
}

pub(crate) fn drive_output(
    mut audio: ResMut<Audio>,
    time: Res<Time>,
    mut exits: MessageReader<AppExit>,
    diagnostics: Option<Res<Metrics>>,
) {
    let realtime = !matches!(time.source(), engine_core::time::TimeSource::Manual { .. });
    audio.drive(time.real_elapsed_secs_f64(), realtime);
    if exits.read().next().is_some()
        && audio.is_recording()
        && let Err(e) = audio.stop_recording()
    {
        engine_core::log::warn!("audio: {e}");
    }
    if let Some(d) = diagnostics {
        let m = audio.meters();
        d.set("audio.voices", audio.voice_count() as f64);
        d.set("audio.peak_db", to_db(m.master_peak) as f64);
    }
}

/// A sound due an occlusion check: voice, position, source entity, occlusion last sent.
type OcclusionCheck = (VoiceId, DVec3, Option<Entity>, f32);

/// Rays cast per frame for occlusion (3 per voice checked).
const OCCLUSION_RAYS_PER_FRAME: usize = 48;
/// How often each sound's line of sight is rechecked, real seconds.
const OCCLUSION_INTERVAL: f64 = 0.1;

/// Muffle sounds that something solid stands between: one ray straight to the sound and two
/// past it (over the top and round the side), so a sound just round a corner or over a low
/// wall is only partly muffled. Dense materials (stone, metal) block more than wood or cloth.
/// Between rooms ([`engine_world::Indoors`]) the doors decide instead: a voice in the next
/// room comes through the open doorway, or muffled through the shut door.
#[allow(clippy::too_many_arguments)]
pub(crate) fn occlusion(
    mut audio: ResMut<Audio>,
    settings: Res<AudioSettings>,
    physics: Res<PhysicsQueries>,
    env: Env,
    time: Res<Time>,
    parents: Query<&ChildOf>,
    indoors: Option<Res<engine_world::Indoors>>,
    mut work: Local<Vec<OcclusionCheck>>,
) {
    if !audio.is_running() {
        return;
    }
    let now = time.real_elapsed_secs_f64();
    let listener = audio.listener;
    let enabled = settings.occlusion;
    work.clear();
    for (id, l) in audio.live.iter() {
        let Some(p) = l.last else { continue };
        if !(l.bus.in_world() || l.bus == crate::Bus::Voice) || (now < l.check_at && enabled) {
            continue;
        }
        if !enabled && l.occlusion == 0.0 {
            continue;
        }
        work.push((*id, p, l.source, l.occlusion));
        if work.len() * 3 >= OCCLUSION_RAYS_PER_FRAME {
            break;
        }
    }
    if work.is_empty() {
        return;
    }
    // The listener's own body (and whatever carries it) never blocks.
    let mut exclude: Vec<Entity> = Vec::new();
    let mut e = audio.listener_entity;
    while let Some(x) = e {
        exclude.push(x);
        e = parents.get(x).ok().map(|c| c.0);
        if exclude.len() > 8 {
            break;
        }
    }
    let up = env.up(listener);
    let indoors = indoors.as_deref();
    for &(id, p, source, last) in work.iter() {
        // In another room: heard through the doors between, whatever the rays say.
        let through_doors = indoors
            .filter(|_| enabled)
            .and_then(|i| crate::rooms::portal_occlusion(i, p, listener));
        let amount = if let Some(a) = through_doors {
            a
        } else if enabled {
            let mut filter = QueryFilter {
                exclude: exclude.clone(),
                ..Default::default()
            };
            filter.exclude.extend(source);
            let target = p + (up * 0.3).as_dvec3();
            let to = (target - listener).as_vec3();
            let dist = to.length();
            if dist < 0.5 {
                0.0
            } else {
                let side = to.cross(up).normalize_or_zero() * (0.25 * dist).clamp(0.5, 3.0);
                let over = up * (0.15 * dist).clamp(0.5, 3.0);
                let mut amount = 0.0;
                for (weight, aim) in [(0.6, Vec3::ZERO), (0.2, over), (0.2, side)] {
                    let goal = target + aim.as_dvec3();
                    let d = (goal - listener).as_vec3();
                    let len = d.length();
                    if let Some(hit) = physics.raycast(listener, d / len, len, &filter)
                        && hit.distance > 0.2
                        && hit.distance < len - 0.25
                    {
                        let density = env.material(hit.surface).density;
                        amount += weight * (0.55 + 0.45 * (density / 2_400.0).min(1.0));
                    }
                }
                amount
            }
        } else {
            0.0
        };
        if let Some(l) = audio.live.get_mut(&id) {
            l.check_at = now + OCCLUSION_INTERVAL;
            l.occlusion = amount;
        }
        if (amount - last).abs() > 0.02 {
            audio.send(Command::SetOcclusion { id, amount });
        }
    }
}

#[cfg(test)]
mod step_tests {
    use super::*;

    /// The same step told twice (two modules each stepping one body) is heard once; the next
    /// real step, both feet of a landing, and another walker's step are all heard.
    #[test]
    fn an_untagged_floor_on_the_ground_sounds_like_the_ground() {
        use engine_world::GroundSample;
        let earth = SurfaceId(4);
        let ground = |h: f64| {
            move || {
                Some(GroundSample {
                    height: h,
                    normal: Vec3::Y,
                    surface: earth,
                })
            }
        };
        // Laid on the terrain: the terrain's earth.
        assert_eq!(
            heard_surface(Some(SurfaceId::DEFAULT), 10.1, ground(10.0)),
            earth
        );
        // A floor up in a house: still untagged.
        assert_eq!(
            heard_surface(Some(SurfaceId::DEFAULT), 13.0, ground(10.0)),
            SurfaceId::DEFAULT
        );
        // Tagged colliders keep their own, and no collider at all is the terrain.
        assert_eq!(
            heard_surface(Some(SurfaceId(2)), 10.0, ground(10.0)),
            SurfaceId(2)
        );
        assert_eq!(heard_surface(None, 10.0, ground(9.0)), earth);
        assert_eq!(heard_surface(None, 10.0, || None), SurfaceId::DEFAULT);
    }

    #[test]
    fn the_same_step_told_twice_is_heard_once() {
        let mut last = LastSteps::default();
        let a = Entity::from_raw_u32(1).unwrap();
        let b = Entity::from_raw_u32(2).unwrap();
        assert!(last.fresh(a, 10.0));
        assert!(last.fresh(a, 10.0), "both feet of a landing, same frame");
        assert!(!last.fresh(a, 10.05), "a flam 50 ms later");
        assert!(last.fresh(b, 10.05), "someone else");
        // A sprint's next step (about 0.26 s) is heard, and so is the one after it.
        assert!(last.fresh(a, 10.26));
        assert!(!last.fresh(a, 10.33));
        assert!(last.fresh(a, 10.52));
    }
}
