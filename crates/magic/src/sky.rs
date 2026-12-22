//! The sky answers (round 24, `engine-design/magic/round-24-plan.md`): spells that work the
//! weather, and weather that works on spells.
//!
//! Magic does not own a sky. It reads the world's [`WeatherState`] and asks a weather module
//! for what it wants by name (`weather.get`, `weather.set`, `weather.lightning`); with no such
//! module nothing here does anything and every spell is what it was.
//!
//! * **Rain spells reach the sky.** A rain spell let go under an open sky is a *sky working*:
//!   what its weave holds picks the weather ([`Calling::of`]: storm calls a storm, frost snow,
//!   light opens the clouds, a veil brings fog). The front arrives in [`FRONT_SECS`], the
//!   working holds [`hold_secs`], and then the weather that was there comes back over
//!   [`LETGO_SECS`]. Under a roof ([`Indoors::sheltered`]) it is the plain rain it always was.
//! * **Wet.** A creature out in rain is [`Soaked`] within seconds and dries over
//!   [`DRY_SECS`] out of it. A soaked body takes storm harm [`WET_STORM`] times over and draws
//!   chains from [`WET_CHAIN_REACH`] times as far; fire does [`WET_FIRE`] of its harm to it, cannot set it alight and dries it a
//!   little; frost puts [`WET_CHILL`] times the chill on it.
//! * **The sky leans** ([`Sky::lean`]): under an open sky storm spells are stronger in a
//!   storm, frost in snow, and fire weaker in rain or snow.
//! * **Sky bolts.** Under an open sky each drop of a storm rain is a real bolt from the cloud
//!   (one for every [`BOLT_SHARE`] drops, [`BOLT_POWER`] times a drop's strength). They wait
//!   for the storm to be overhead (a called storm's front takes seconds to arrive), then come
//!   down one every [`BOLT_GAP_SECS`], each on a foe of the caster's that stands on the
//!   rain's ground if one does. And under a storm a storm spell that strikes a soaked body
//!   draws one more down on it, at most one every [`BOLT_EVERY_SECS`] a caster. A called
//!   bolt is a clean strike: the weather module lights the cloud over it from within and
//!   rolls its thunder (`in_cloud`), magic draws the channel and lands the blow within
//!   [`BOLT_REACH_M`]. (The weather's own ground strike throws everything within 14 m, fells
//!   trees and starts fires: right for a storm's own bolt, too much for one called every few
//!   seconds beside the caster.)

use engine_core::math::{DVec3, Vec3};
use engine_core::prelude::*;
use engine_core::registry::{ApiRegistry, call_api};
use engine_world::{Factions, Indoors, PrecipitationKind, WeatherState};
use serde_json::{Value, json};

use crate::caster::Vitality;
use crate::design::CastType;
use crate::looks::LookCmd;
use crate::runtime::{
    Allegiance, CastInfo, CreatureFilter, HitQueue, MagicQueue, PendingHit, roll,
};
use crate::schools::{Element, Mastery, Status};
use crate::status::{Afflictions, Dot};

/// Seconds a called front takes to arrive.
pub const FRONT_SECS: f32 = 8.0;
/// Seconds a sky working holds at ordinary mastery ([`hold_secs`]).
pub const HOLD_SECS: f32 = 120.0;
/// Seconds the old weather takes to come back once a working lets go.
pub const LETGO_SECS: f32 = 45.0;
/// Seconds after asking for a front that the weather gets its own front time back.
pub const FRONT_BACK_SECS: f32 = 1.0;
/// How much storm (0..1, [`WeatherState::storm`]) counts as a storm overhead.
pub const STORM_AT: f32 = 0.3;
/// How much rain (mm/h) wets anyone.
pub const RAIN_AT: f32 = 0.5;
/// Wetness (0..1) from which a body is soaked.
pub const SOAKED_AT: f32 = 0.5;
/// Seconds a drenched body takes to dry out of the rain.
pub const DRY_SECS: f32 = 45.0;
/// How many times faster a burning body dries.
pub const BURNING_DRIES: f32 = 4.0;
/// Storm harm on a soaked body.
pub const WET_STORM: f32 = 1.5;
/// Fire harm on a soaked body.
pub const WET_FIRE: f32 = 0.6;
/// Chill put on a soaked body, times over.
pub const WET_CHILL: f32 = 2.0;
/// How much further a chain leaps to a soaked body.
pub const WET_CHAIN_REACH: f32 = 1.5;
/// Wetness a fire blow takes off a body.
pub const FIRE_DRIES: f32 = 0.35;
/// What the sky adds to the element it favours.
pub const LEAN: f32 = 1.25;
/// What rain and snow leave of fire.
pub const FIRE_IN_RAIN: f32 = 0.8;
/// Seconds between the bolts one caster can draw down by striking the soaked.
pub const BOLT_EVERY_SECS: f32 = 4.0;
/// Seconds after the blow that drew it that such a bolt lands.
pub const BOLT_DELAY_SECS: f32 = 0.4;
/// How far round where a sky bolt lands it strikes, meters.
pub const BOLT_REACH_M: f32 = 3.0;
/// A storm rain under an open sky sends one bolt for this many drops.
pub const BOLT_SHARE: u32 = 3;
/// A rain's sky bolt, in drops' strength.
pub const BOLT_POWER: f32 = 6.0;
/// Seconds between the bolts of one storm as it comes down on a rain's ground.
pub const BOLT_GAP_SECS: f32 = 0.45;
/// A rain's bolts wait this long for the storm to be overhead, seconds; then they are lost.
pub const BOLT_WAIT_SECS: f32 = 14.0;
/// A rain's bolt finds a foe of its caster's standing on the rain's ground or within this
/// far of its edge, meters. (It was 8: on film a pack still running in stood 13 to 16 m from
/// the middle of the storm called in its path, and all four bolts fell on the one wolf that
/// was ahead of the rest.)
pub const BOLT_SEEK_M: f32 = 14.0;
/// A called bolt's channel is drawn from this high over where it lands, meters, and within
/// this far to the side.
pub const BOLT_TOP_M: f64 = 260.0;
pub const BOLT_LEAN_M: f64 = 45.0;
/// How wide the channel is drawn, meters, and how long it shows, seconds.
pub const BOLT_WIDTH_M: f32 = 0.5;
pub const BOLT_SHOW_SECS: f32 = 0.3;
/// A bolt drawn down on a soaked body, in the strength of the blow that drew it.
pub const FINISH_POWER: f32 = 1.5;

/// What a rain spell asks of the sky.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Calling {
    Storm,
    Blizzard,
    Snow,
    Clear,
    Fog,
}

impl Calling {
    pub const ALL: [Calling; 5] = [
        Calling::Storm,
        Calling::Blizzard,
        Calling::Snow,
        Calling::Clear,
        Calling::Fog,
    ];

    /// The weather module's name for it (`weather.set`'s preset).
    pub fn preset(self) -> &'static str {
        match self {
            Calling::Storm => "storm",
            Calling::Blizzard => "blizzard",
            Calling::Snow => "snow",
            Calling::Clear => "clear",
            Calling::Fog => "fog",
        }
    }

    /// The calling by its preset name.
    pub fn named(preset: &str) -> Option<Calling> {
        Calling::ALL.into_iter().find(|c| c.preset() == preset)
    }

    /// What a weave's effects ask of the sky, if anything: storm a storm (with frost a
    /// blizzard), frost snow, fire with frost the fog their steam is, light an open sky, a
    /// veil fog. Stone, blood and the rest fall as they always did and leave the weather be.
    pub fn of<S: AsRef<str>>(effects: &[S]) -> Option<Calling> {
        let has = |key: &str| effects.iter().any(|e| e.as_ref() == key);
        if has("storm") {
            Some(if has("frost") {
                Calling::Blizzard
            } else {
                Calling::Storm
            })
        } else if has("frost") {
            Some(if has("fire") {
                Calling::Fog
            } else {
                Calling::Snow
            })
        } else if has("light") {
            Some(Calling::Clear)
        } else if has("veil") {
            Some(Calling::Fog)
        } else {
            None
        }
    }
}

/// Seconds a caster of this mastery holds the sky: [`HOLD_SECS`], half as long again for an
/// Expert, twice for a Master and beyond.
pub fn hold_secs(mastery: Mastery) -> f32 {
    HOLD_SECS
        * if mastery >= Mastery::Master {
            2.0
        } else if mastery >= Mastery::Expert {
            1.5
        } else {
            1.0
        }
}

/// The weather a caster is holding.
#[derive(Debug, Clone, PartialEq)]
pub struct Skyworking {
    pub caster: Option<Entity>,
    pub calling: Calling,
    pub left_s: f32,
    pub total_s: f32,
    /// What the weather was told to be before the first working (its preset and whether it
    /// chose its own weather), to give back.
    pub before: Option<(String, bool)>,
    /// Told to let go, not yet done.
    pub letting_go: bool,
}

/// Asked of the weather module at the end of the step ([`ask_weather`]).
#[derive(Debug, Clone, PartialEq)]
pub enum Ask {
    Call {
        calling: Calling,
        caster: Option<Entity>,
        secs: f32,
    },
    LetGo,
    Strike(DVec3),
    /// Give the weather back its own front time (seconds).
    Front(f32),
}

/// What the sky is doing, as magic sees it. Rewritten each step from the world's
/// [`WeatherState`].
#[derive(Resource, Debug, Clone, Default)]
pub struct Sky {
    /// A weather module is there to answer.
    pub present: bool,
    /// Storm overhead, 0..1.
    pub storm: f32,
    /// Rain, mm/h (0 while it snows).
    pub rain_mm_h: f32,
    /// It snows.
    pub snow: bool,
    pub fog: f32,
    /// The working a caster holds, if any.
    pub working: Option<Skyworking>,
    pub asks: Vec<Ask>,
    /// Seconds until each caster may draw the next bolt down.
    pub bolt_wait: Vec<(Entity, f32)>,
    /// Bolts drawn down and not yet landed: seconds to go, whose, where.
    pub pending: Vec<(f32, CastInfo, DVec3)>,
    /// A storm rain's bolts that wait for the storm to be overhead, oldest first.
    pub waiting: Vec<Waiting>,
    /// Seconds until the next waiting bolt may come down.
    pub next_bolt: f32,
    /// Foes the bolts now coming down have found already (each first takes one).
    pub sought: Vec<Entity>,
    /// The weather's own front time, to give back once the front magic asked for is on its
    /// way: seconds to go, and the time (a weather module uses one front time for every
    /// change, its own later ones too).
    pub front_back: Option<(f32, f32)>,
}

/// A storm rain's bolt that waits for its cloud.
#[derive(Debug, Clone)]
pub struct Waiting {
    pub cast: CastInfo,
    /// Where the rain meant it to land.
    pub at: DVec3,
    /// The rain's ground: its middle and how far it reaches, meters.
    pub center: DVec3,
    pub reach: f32,
    pub waited_s: f32,
}

impl Sky {
    pub fn stormy(&self) -> bool {
        self.storm >= STORM_AT
    }

    pub fn raining(&self) -> bool {
        self.rain_mm_h >= RAIN_AT
    }

    /// What the weather does to an element's harm under an open sky.
    pub fn lean(&self, element: Element) -> f32 {
        match element {
            Element::Storm if self.stormy() => LEAN,
            Element::Frost if self.snow => LEAN,
            Element::Fire if self.raining() || self.snow => FIRE_IN_RAIN,
            _ => 1.0,
        }
    }

    /// Takes the world's weather in.
    pub fn read(&mut self, weather: &WeatherState) {
        let wet = weather.precipitation_mm_h.max(0.0);
        self.snow = wet > 0.05 && weather.precipitation_kind == PrecipitationKind::Snow;
        self.rain_mm_h = match weather.precipitation_kind {
            PrecipitationKind::Rain | PrecipitationKind::Sleet | PrecipitationKind::Hail => wet,
            _ => 0.0,
        };
        self.storm = weather.storm.clamp(0.0, 1.0);
        self.fog = weather.fog.clamp(0.0, 1.0);
    }
}

/// Whether the sky is over a point: not under a roof.
pub fn open(indoors: Option<&Indoors>, at: DVec3) -> bool {
    indoors.is_none_or(|i| !i.sheltered(at))
}

/// How wet a body is, 0..1. Rain puts it on creatures in the open; it is taken off once dry.
#[derive(Component, Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Soaked {
    pub wet: f32,
}

impl Soaked {
    pub fn soaked(&self) -> bool {
        self.wet >= SOAKED_AT
    }

    /// Wetness a second in rain of `mm_h`: soaked in five seconds of drizzle, in two of a
    /// downpour.
    pub fn rate(mm_h: f32) -> f32 {
        (0.08 + 0.02 * mm_h.max(0.0)).min(0.3)
    }

    pub fn rain(&mut self, mm_h: f32, dt: f32) {
        self.wet = (self.wet + Self::rate(mm_h) * dt).min(1.0);
    }

    pub fn dry(&mut self, dt: f32, burning: bool) {
        let k = if burning { BURNING_DRIES } else { 1.0 };
        self.wet = (self.wet - k * dt / DRY_SECS).max(0.0);
    }
}

/// What the sky and the wet do to one blow of an element landing at `at`: the multiplier on
/// its harm. A fire blow dries a soaked body a little.
pub fn weigh(
    sky: Option<&Sky>,
    indoors: Option<&Indoors>,
    soaked: Option<&mut Soaked>,
    element: Element,
    at: DVec3,
) -> f32 {
    let mut k = 1.0;
    if let Some(sky) = sky
        && open(indoors, at)
    {
        k *= sky.lean(element);
    }
    if let Some(s) = soaked
        && s.soaked()
    {
        match element {
            Element::Storm => k *= WET_STORM,
            Element::Fire => {
                k *= WET_FIRE;
                s.wet = (s.wet - FIRE_DRIES).max(0.0);
            }
            _ => {}
        }
    }
    k
}

/// The stacks of a status a blow puts on a body that may be soaked: no fire takes on the
/// soaked, and chill bites [`WET_CHILL`] times as deep.
pub fn stacks(soaked: Option<&Soaked>, status: Status, n: f32) -> f32 {
    match (soaked.is_some_and(|s| s.soaked()), status) {
        (true, Status::Burning) => 0.0,
        (true, Status::Chilled) => n * WET_CHILL,
        _ => n,
    }
}

/// What spells hand the sky this step (`MagicQueue::sky`).
#[derive(Debug, Clone)]
pub enum NewSky {
    /// A rain spell was let go by a caster standing at `from`.
    Rain { cast: CastInfo, from: DVec3 },
    /// A storm rain's drop that is to be a bolt from the cloud: where the rain meant it to
    /// land, and the rain's ground (its middle and reach).
    Bolt {
        cast: CastInfo,
        at: DVec3,
        center: DVec3,
        reach: f32,
    },
    /// A storm blow landed on this body: under a storm the sky may finish it.
    Struck {
        cast: CastInfo,
        body: Entity,
        at: DVec3,
    },
}

/// The weather turned at a caster's call (`calling` is what came), or their working let go
/// (`None`).
#[derive(Message, Debug, Clone, Copy, PartialEq)]
pub struct SkyTurned {
    pub caster: Option<Entity>,
    pub calling: Option<Calling>,
}

/// A bolt a caster called came down.
#[derive(Message, Debug, Clone, Copy, PartialEq)]
pub struct SkyBolt {
    pub caster: Option<Entity>,
    pub at: DVec3,
}

/// Whether a rain's drops come down as bolts from the cloud: a storm rain, a weather module
/// there to draw them, and open sky over where it falls.
pub fn bolts_from_cloud(
    sky: Option<&Sky>,
    indoors: Option<&Indoors>,
    cast: &CastInfo,
    center: DVec3,
) -> bool {
    sky.is_some_and(|s| s.present)
        && cast.spell.cast == CastType::Rain
        && cast.spell.element() == Some(Element::Storm)
        && cast.spell.payload.damage > 0.0
        && open(indoors, center + DVec3::Y)
}

/// How many bolts a rain of `drops` sends from the cloud.
pub fn bolts_of(drops: u32) -> u32 {
    drops.div_ceil(BOLT_SHARE).max(1)
}

/// Reads the weather (`MagicSet::Carriers`, first).
pub fn read_sky(
    weather: Option<Res<WeatherState>>,
    apis: Option<Res<ApiRegistry>>,
    mut sky: ResMut<Sky>,
) {
    let present = weather.is_some()
        && apis.is_some_and(|a| a.get("weather.set").is_some() && a.get("weather.get").is_some());
    if sky.present != present {
        sky.present = present;
    }
    match weather {
        Some(w) => sky.read(&w),
        None if sky.storm != 0.0 || sky.rain_mm_h != 0.0 || sky.snow || sky.fog != 0.0 => {
            sky.storm = 0.0;
            sky.rain_mm_h = 0.0;
            sky.snow = false;
            sky.fog = 0.0;
        }
        None => {}
    }
}

/// Rain soaks whoever stands out in it, and the wet dry.
#[allow(clippy::type_complexity)]
pub fn soak(
    time: Res<Time>,
    sky: Res<Sky>,
    indoors: Option<Res<Indoors>>,
    mut bodies: Query<
        (
            Entity,
            &GlobalTransform,
            Option<&mut Soaked>,
            Option<&mut Afflictions>,
            Option<&Vitality>,
        ),
        CreatureFilter,
    >,
    mut commands: Commands,
) {
    let dt = time.delta_secs();
    let raining = sky.raining();
    for (e, gt, soaked, aff, vitality) in &mut bodies {
        let out = raining && open(indoors.as_deref(), gt.translation() + DVec3::Y);
        match soaked {
            Some(mut s) => {
                let burning = aff.as_ref().is_some_and(|a| a.burning.active());
                if out {
                    s.rain(sky.rain_mm_h, dt);
                } else {
                    s.dry(dt, burning);
                }
                // Rain puts a burning body out.
                if burning
                    && out
                    && s.soaked()
                    && let Some(mut a) = aff
                {
                    a.burning = Dot::default();
                }
                if s.wet <= 0.0 && !out {
                    commands.entity(e).try_remove::<Soaked>();
                }
            }
            None if out && vitality.is_none_or(|v| !v.down()) => {
                commands.entity(e).try_insert(Soaked {
                    wet: Soaked::rate(sky.rain_mm_h) * dt,
                });
            }
            None => {}
        }
    }
}

/// How wet a body says it is to other modules (`engine_world::Statuses::wet`): its soaking in
/// steps of a twentieth, so readers are not woken every step a body dries a hair.
pub fn shown_wet(soaked: Option<&Soaked>) -> f32 {
    soaked.map_or(0.0, |s| (s.wet.clamp(0.0, 1.0) * 20.0).round() / 20.0)
}

/// Bodies magic keeps no afflictions on still say how wet they are: sound (squelching steps,
/// drips), the HUD, a shiver and those who seek shelter read `Statuses::wet`. (A body with
/// afflictions has it written with its other statuses, in `status::tick_afflictions`.)
#[allow(clippy::type_complexity)]
pub fn tell_wet(
    mut commands: Commands,
    mut wet: Query<(Entity, &Soaked, Option<&mut engine_world::Statuses>), Without<Afflictions>>,
    mut dry: Query<&mut engine_world::Statuses, (Without<Soaked>, Without<Afflictions>)>,
) {
    for (e, s, shown) in &mut wet {
        let w = shown_wet(Some(s));
        match shown {
            Some(mut st) => {
                if st.wet != w {
                    st.wet = w;
                }
            }
            None if w > 0.0 => {
                commands.entity(e).try_insert(engine_world::Statuses {
                    wet: w,
                    ..Default::default()
                });
            }
            None => {}
        }
    }
    for mut st in &mut dry {
        if st.wet != 0.0 {
            st.wet = 0.0;
        }
    }
}

/// The foe of the caster's a waiting bolt comes down on: one standing under open sky on the
/// rain's ground (or within [`BOLT_SEEK_M`] of it), a foe no bolt of this storm has found yet
/// before one that has, the nearest to where the rain meant the bolt. `None`: it lands where
/// it was meant.
fn seek(
    bolt: &Waiting,
    sought: &[Entity],
    creatures: &Query<(Entity, &GlobalTransform, Allegiance, Option<&Vitality>), CreatureFilter>,
    factions: Option<&Factions>,
    indoors: Option<&Indoors>,
) -> Option<(Entity, DVec3)> {
    let flat = |a: DVec3, b: DVec3| DVec3::new(a.x - b.x, 0.0, a.z - b.z).length();
    let mut best: Option<(bool, f64, Entity, DVec3)> = None;
    for (o, gt, oc, v) in creatures {
        if Some(o) == bolt.cast.caster || v.is_some_and(|v| v.down()) {
            continue;
        }
        let foe = bolt.cast.foe(o, oc.caster, oc.faction, factions);
        let p = gt.translation();
        if !foe
            || flat(p, bolt.center) > (bolt.reach + BOLT_SEEK_M) as f64
            || (p.y - bolt.center.y).abs() > 6.0
            || !open(indoors, p + DVec3::Y)
        {
            continue;
        }
        let found = sought.contains(&o);
        let d = flat(p, bolt.at);
        if best.is_none_or(|(f, bd, _, _)| (found, d) < (f, bd)) {
            best = Some((found, d, o, p));
        }
    }
    best.map(|(_, _, o, p)| (o, p))
}

/// Lands a sky bolt: the weather module is asked to light the cloud over it, the channel is
/// drawn, and whoever a called bolt may strike within [`BOLT_REACH_M`] of where it comes down
/// takes the cast's blow.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn land(
    cast: &CastInfo,
    at: DVec3,
    sky: &mut Sky,
    hits: &mut HitQueue,
    creatures: &Query<(Entity, &GlobalTransform, Allegiance, Option<&Vitality>), CreatureFilter>,
    factions: Option<&Factions>,
    told: &mut MessageWriter<SkyBolt>,
    looks: &mut Vec<LookCmd>,
) {
    sky.asks.push(Ask::Strike(at));
    // The channel: from high in the cloud, a little to one side, and a thinner twin beside
    // it (the stroke and its return).
    let lean = |salt: u64| (roll(cast.seed as u64, salt) as f64 * 2.0 - 1.0) * BOLT_LEAN_M;
    let top = at + DVec3::new(lean(41), BOLT_TOP_M, lean(42));
    for (from, width) in [
        (top, BOLT_WIDTH_M),
        (
            top + DVec3::new(lean(43) * 0.1, 0.0, lean(44) * 0.1),
            BOLT_WIDTH_M * 0.4,
        ),
    ] {
        looks.push(LookCmd::Beam {
            from,
            to: at,
            look: cast.spell.weave.key.clone(),
            color: cast.spell.weave.color,
            width,
            secs: BOLT_SHOW_SECS,
        });
    }
    hits.0.push(PendingHit {
        cast: cast.clone(),
        target: None,
        point: at,
        normal: Vec3::Y,
        dir: Vec3::NEG_Y,
        multi: false,
        impact: true,
        reacts: true,
        expire: false,
    });
    // Whoever stands within reach takes it: where the world has sides the caster's foes only
    // (a called bolt leaves the flock and the shepherd be), else all but the caster.
    let harmful = cast.spell.payload.harmful();
    for (o, gt, oc, v) in creatures {
        if v.is_some_and(|v| v.down()) {
            continue;
        }
        if harmful && !cast.picks(o, oc.caster, oc.faction, factions) {
            continue;
        }
        let body = gt.translation() + DVec3::Y;
        let d = body - at;
        if DVec3::new(d.x, 0.0, d.z).length() > BOLT_REACH_M as f64 || d.y.abs() > 2.5 {
            continue;
        }
        hits.0.push(PendingHit {
            cast: cast.clone(),
            target: Some(o),
            point: body,
            normal: Vec3::Y,
            dir: d.as_vec3().normalize_or(Vec3::NEG_Y),
            multi: true,
            impact: false,
            reacts: true,
            expire: false,
        });
    }
    told.write(SkyBolt {
        caster: cast.caster,
        at,
    });
}

/// What spells asked of the sky this step: workings begun, bolts landed, and the working in
/// force run down (`MagicSet::Carriers`).
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn sky_works(
    time: Res<Time>,
    indoors: Option<Res<Indoors>>,
    factions: Option<Res<Factions>>,
    sky: ResMut<Sky>,
    mut queue: ResMut<MagicQueue>,
    mut hits: ResMut<HitQueue>,
    creatures: Query<(Entity, &GlobalTransform, Allegiance, Option<&Vitality>), CreatureFilter>,
    soaked: Query<&Soaked>,
    mut told: MessageWriter<SkyBolt>,
) {
    let dt = time.delta_secs();
    let new = std::mem::take(&mut queue.sky);
    let idle = new.is_empty()
        && sky.working.is_none()
        && sky.bolt_wait.is_empty()
        && sky.pending.is_empty()
        && sky.waiting.is_empty()
        && sky.front_back.is_none();
    if idle {
        return;
    }
    let sky = sky.into_inner();
    sky.bolt_wait.retain_mut(|(_, t)| {
        *t -= dt;
        *t > 0.0
    });
    if let Some(w) = &mut sky.working {
        w.left_s -= dt;
        if w.left_s <= 0.0 && !w.letting_go {
            w.letting_go = true;
            sky.asks.push(Ask::LetGo);
        }
    }
    if let Some((t, own)) = &mut sky.front_back {
        *t -= dt;
        if *t <= 0.0 {
            let own = *own;
            sky.front_back = None;
            sky.asks.push(Ask::Front(own));
        }
    }
    // Bolts drawn down a moment ago land.
    let mut due = Vec::new();
    sky.pending.retain_mut(|(t, cast, at)| {
        *t -= dt;
        if *t <= 0.0 {
            due.push((cast.clone(), *at));
        }
        *t > 0.0
    });
    for (cast, at) in due {
        land(
            &cast,
            at,
            sky,
            &mut hits,
            &creatures,
            factions.as_deref(),
            &mut told,
            &mut queue.looks,
        );
    }
    // A storm rain's bolts come down once the storm is overhead, one after another, each on
    // a foe of the caster's if one stands on the rain's ground.
    sky.next_bolt = (sky.next_bolt - dt).max(0.0);
    for w in &mut sky.waiting {
        w.waited_s += dt;
    }
    sky.waiting.retain(|w| w.waited_s < BOLT_WAIT_SECS);
    if sky.stormy() && sky.next_bolt <= 0.0 && !sky.waiting.is_empty() {
        let w = sky.waiting.remove(0);
        let found = seek(
            &w,
            &sky.sought,
            &creatures,
            factions.as_deref(),
            indoors.as_deref(),
        );
        let at = match found {
            Some((foe, at)) => {
                if !sky.sought.contains(&foe) {
                    sky.sought.push(foe);
                }
                at
            }
            None => w.at,
        };
        sky.next_bolt = BOLT_GAP_SECS;
        land(
            &w.cast,
            at,
            sky,
            &mut hits,
            &creatures,
            factions.as_deref(),
            &mut told,
            &mut queue.looks,
        );
    }
    if sky.waiting.is_empty() {
        sky.sought.clear();
    }
    if !sky.present {
        return;
    }
    for n in new {
        match n {
            NewSky::Rain { cast, from } => {
                if !open(indoors.as_deref(), from) {
                    continue;
                }
                let Some(calling) = Calling::of(&cast.spell.design.effects) else {
                    continue;
                };
                sky.asks.push(Ask::Call {
                    calling,
                    caster: cast.caster,
                    secs: hold_secs(cast.spell.mastery),
                });
            }
            NewSky::Bolt {
                cast,
                at,
                center,
                reach,
            } => sky.waiting.push(Waiting {
                cast,
                at,
                center,
                reach,
                waited_s: 0.0,
            }),
            NewSky::Struck { cast, body, at } => {
                // A rain's own bolts and reactions draw nothing more.
                if !sky.stormy() || cast.reaction || cast.spell.cast == CastType::Rain {
                    continue;
                }
                let Some(me) = cast.caster else { continue };
                if !soaked.get(body).is_ok_and(|s| s.soaked())
                    || !open(indoors.as_deref(), at)
                    || sky.bolt_wait.iter().any(|(e, _)| *e == me)
                {
                    continue;
                }
                sky.bolt_wait.push((me, BOLT_EVERY_SECS));
                let bolt = CastInfo {
                    scale: cast.scale * FINISH_POWER,
                    seed: cast.seed.wrapping_add(7919),
                    reaction: true,
                    ..cast
                };
                sky.pending.push((BOLT_DELAY_SECS, bolt, at));
            }
        }
    }
}

/// The weather module's own front time, seconds: the one magic is about to give back if it
/// holds one, else what the module's `Weather` resource says (`None` where it has none).
fn own_front(world: &mut World) -> Option<f32> {
    if let Some((_, own)) = world.resource::<Sky>().front_back {
        return Some(own);
    }
    let weather = call_api(world, "resource.get", json!({ "name": "Weather" })).ok()?;
    weather
        .get("transition_s")
        .and_then(Value::as_f64)
        .map(|t| t as f32)
}

/// Once the front just asked for has set out, the weather gets its own front time back.
fn give_front_back(world: &mut World, own: Option<f32>) {
    if let Some(own) = own {
        world.resource_mut::<Sky>().front_back = Some((FRONT_BACK_SECS, own));
    }
}

/// Asks the weather module for what this step wanted of it (after `MagicSet::Flush`).
pub fn ask_weather(world: &mut World) {
    let asks = match world.get_resource_mut::<Sky>() {
        Some(mut sky) if !sky.asks.is_empty() => std::mem::take(&mut sky.asks),
        _ => return,
    };
    for ask in asks {
        match ask {
            Ask::Strike(at) => {
                // The cloud over it lit from within, and its thunder: the channel is magic's
                // own (see the module's notes on why not the weather's ground strike).
                let _ = call_api(
                    world,
                    "weather.lightning",
                    json!({ "at": [at.x, at.y, at.z], "in_cloud": true }),
                );
            }
            Ask::Front(own) => {
                let _ = call_api(
                    world,
                    "resource.set",
                    json!({ "name": "Weather", "value": { "transition_s": own } }),
                );
            }
            Ask::Call {
                calling,
                caster,
                secs,
            } => {
                // The first working remembers the weather it found; one laid over it keeps
                // that memory, so the sky goes back to what it was before any of them.
                let held = world
                    .resource::<Sky>()
                    .working
                    .as_ref()
                    .and_then(|w| w.before.clone());
                let before = held.or_else(|| {
                    let now = call_api(world, "weather.get", json!({})).ok()?;
                    Some((
                        now.get("target")?.as_str()?.to_string(),
                        now.get("auto").and_then(Value::as_bool).unwrap_or(false),
                    ))
                });
                let own = own_front(world);
                let set = call_api(
                    world,
                    "weather.set",
                    json!({
                        "preset": calling.preset(),
                        "transition_s": FRONT_SECS,
                        "auto": false,
                    }),
                );
                if set.is_err() {
                    continue;
                }
                give_front_back(world, own);
                world.resource_mut::<Sky>().working = Some(Skyworking {
                    caster,
                    calling,
                    left_s: secs,
                    total_s: secs,
                    before,
                    letting_go: false,
                });
                world.write_message(SkyTurned {
                    caster,
                    calling: Some(calling),
                });
            }
            Ask::LetGo => {
                let Some(w) = world.resource_mut::<Sky>().working.take() else {
                    continue;
                };
                if let Some((preset, auto)) = &w.before {
                    let own = own_front(world);
                    let _ = call_api(
                        world,
                        "weather.set",
                        json!({
                            "preset": preset,
                            "transition_s": LETGO_SECS,
                            "auto": auto,
                        }),
                    );
                    give_front_back(world, own);
                }
                world.write_message(SkyTurned {
                    caster: w.caster,
                    calling: None,
                });
            }
        }
    }
}

/// What `magic.sky` says.
pub fn describe(world: &World) -> Value {
    let Some(sky) = world.get_resource::<Sky>() else {
        return json!({ "present": false });
    };
    json!({
        "present": sky.present,
        "storm": sky.storm,
        "rain_mm_h": sky.rain_mm_h,
        "snow": sky.snow,
        "fog": sky.fog,
        "working": sky.working.as_ref().map(|w| json!({
            "calling": w.calling.preset(),
            "caster": w.caster.map(|c| c.to_bits()),
            "left_s": w.left_s.max(0.0),
            "total_s": w.total_s,
            "before": w.before.as_ref().map(|b| b.0.clone()),
        })),
        "bolts_waiting": sky.waiting.len(),
        "lean": {
            "fire": sky.lean(Element::Fire),
            "frost": sky.lean(Element::Frost),
            "storm": sky.lean(Element::Storm),
        },
    })
}

pub fn register(app: &mut App) {
    app.init_resource::<Sky>()
        .add_message::<SkyTurned>()
        .add_message::<SkyBolt>();
    app.register_component::<Soaked>(
        "How wet a body is (wet 0..1, soaked from 0.5): rain puts it on creatures in the open. \
         The soaked take storm hard and draw chains, shrug fire off and freeze fast.",
    );
    app.register_api(
        "magic.sky",
        "What the sky is doing to magic: whether a weather module answers, storm, rain, snow \
         and fog as spells see them, the working a caster holds (calling, seconds left, the \
         weather it will give back) and how the sky leans on fire, frost and storm now. \
         call: begin a working as a rain spell would (storm, blizzard, snow, clear, fog) for \
         secs seconds; \"none\" lets the working go.",
        r#"{"call": "storm", "secs": 120}"#,
        |world, args| {
            if let Some(call) = args.get("call").and_then(Value::as_str) {
                let ask = if call == "none" {
                    Ask::LetGo
                } else {
                    let calling = Calling::named(call).ok_or_else(|| {
                        format!(
                            "No calling named {call:?}. Use storm, blizzard, snow, clear, fog \
                             or none."
                        )
                    })?;
                    Ask::Call {
                        calling,
                        caster: None,
                        secs: args
                            .get("secs")
                            .and_then(Value::as_f64)
                            .map_or(HOLD_SECS, |s| s.max(1.0) as f32),
                    }
                };
                let present = world.get_resource::<Sky>().is_some_and(|s| s.present)
                    || world
                        .get_resource::<ApiRegistry>()
                        .is_some_and(|a| a.get("weather.set").is_some());
                if !present {
                    return Err("No weather module answers here: the sky cannot be called.".into());
                }
                world.resource_mut::<Sky>().asks.push(ask);
                ask_weather(world);
            }
            Ok(describe(world))
        },
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_weave_asks_the_sky_for_its_own_weather() {
        assert_eq!(Calling::of(&["storm"]), Some(Calling::Storm));
        assert_eq!(Calling::of(&["frost", "storm"]), Some(Calling::Blizzard));
        assert_eq!(Calling::of(&["frost"]), Some(Calling::Snow));
        assert_eq!(Calling::of(&["fire", "frost"]), Some(Calling::Fog));
        assert_eq!(Calling::of(&["light"]), Some(Calling::Clear));
        assert_eq!(Calling::of(&["veil"]), Some(Calling::Fog));
        // Meteors and blood rain fall as they always did.
        assert_eq!(Calling::of(&["stone"]), None);
        assert_eq!(Calling::of(&["fire"]), None);
        assert_eq!(Calling::of(&["blood"]), None);
        for c in Calling::ALL {
            assert_eq!(Calling::named(c.preset()), Some(c));
        }
    }

    #[test]
    fn a_master_holds_the_sky_twice_as_long() {
        assert_eq!(hold_secs(Mastery::Novice), HOLD_SECS);
        assert_eq!(hold_secs(Mastery::Adept), HOLD_SECS);
        assert_eq!(hold_secs(Mastery::Expert), HOLD_SECS * 1.5);
        assert_eq!(hold_secs(Mastery::Master), HOLD_SECS * 2.0);
        assert_eq!(hold_secs(Mastery::Ascended3), HOLD_SECS * 2.0);
    }

    fn sky(storm: f32, mm_h: f32, kind: PrecipitationKind) -> Sky {
        let mut s = Sky::default();
        s.read(&WeatherState {
            storm,
            precipitation_mm_h: mm_h,
            precipitation_kind: kind,
            ..WeatherState::default()
        });
        s
    }

    #[test]
    fn the_sky_leans_on_the_element_it_carries() {
        let clear = sky(0.0, 0.0, PrecipitationKind::None);
        for e in [
            Element::Fire,
            Element::Frost,
            Element::Storm,
            Element::Blood,
        ] {
            assert_eq!(clear.lean(e), 1.0);
        }
        let storm = sky(0.8, 12.0, PrecipitationKind::Rain);
        assert!(storm.stormy() && storm.raining() && !storm.snow);
        assert_eq!(storm.lean(Element::Storm), LEAN);
        assert_eq!(storm.lean(Element::Fire), FIRE_IN_RAIN);
        assert_eq!(storm.lean(Element::Frost), 1.0);
        let snow = sky(0.0, 2.0, PrecipitationKind::Snow);
        assert!(snow.snow && !snow.raining());
        assert_eq!(snow.lean(Element::Frost), LEAN);
        assert_eq!(snow.lean(Element::Fire), FIRE_IN_RAIN);
        assert_eq!(snow.lean(Element::Storm), 1.0);
    }

    #[test]
    fn rain_soaks_in_seconds_and_the_wet_dry_slowly() {
        let mut s = Soaked::default();
        let mut t = 0.0;
        while !s.soaked() {
            s.rain(2.0, 0.1);
            t += 0.1;
        }
        assert!((3.5..5.5).contains(&t), "drizzle soaked in {t} s");
        let mut s = Soaked::default();
        let mut t = 0.0;
        while !s.soaked() {
            s.rain(25.0, 0.1);
            t += 0.1;
        }
        assert!(t < 2.0, "a downpour soaked in {t} s");
        // Drenched, then under a roof: dry after DRY_SECS, a burning body four times sooner.
        let mut s = Soaked { wet: 1.0 };
        s.dry(DRY_SECS * 0.5, false);
        assert!(s.soaked() && s.wet < 0.51);
        s.dry(DRY_SECS * 0.5, false);
        assert_eq!(s.wet, 0.0);
        let mut s = Soaked { wet: 1.0 };
        s.dry(DRY_SECS / BURNING_DRIES, true);
        assert_eq!(s.wet, 0.0);
    }

    #[test]
    fn the_soaked_take_storm_hard_and_shrug_fire_off() {
        let at = DVec3::ZERO;
        let mut wet = Soaked { wet: 1.0 };
        assert_eq!(
            weigh(None, None, Some(&mut wet), Element::Storm, at),
            WET_STORM
        );
        assert_eq!(wet.wet, 1.0);
        // Fire is weak on the wet and dries them: the third blow finds a dry body.
        assert_eq!(
            weigh(None, None, Some(&mut wet), Element::Fire, at),
            WET_FIRE
        );
        assert!((wet.wet - (1.0 - FIRE_DRIES)).abs() < 1e-6);
        assert_eq!(
            weigh(None, None, Some(&mut wet), Element::Fire, at),
            WET_FIRE
        );
        assert!(!wet.soaked());
        assert_eq!(weigh(None, None, Some(&mut wet), Element::Fire, at), 1.0);
        // A damp body is not a soaked one.
        let mut damp = Soaked { wet: 0.3 };
        assert_eq!(weigh(None, None, Some(&mut damp), Element::Storm, at), 1.0);
        // Soaked under a storm: both count.
        let storm = sky(0.8, 12.0, PrecipitationKind::Rain);
        let mut wet = Soaked { wet: 1.0 };
        let k = weigh(Some(&storm), None, Some(&mut wet), Element::Storm, at);
        assert!((k - LEAN * WET_STORM).abs() < 1e-6);
    }

    #[test]
    fn no_fire_takes_on_the_soaked_and_chill_bites_twice() {
        let wet = Soaked { wet: 0.8 };
        let damp = Soaked { wet: 0.2 };
        assert_eq!(stacks(Some(&wet), Status::Burning, 1.0), 0.0);
        assert_eq!(stacks(Some(&wet), Status::Chilled, 1.0), WET_CHILL);
        assert_eq!(stacks(Some(&wet), Status::Shocked, 1.0), 1.0);
        assert_eq!(stacks(Some(&damp), Status::Burning, 1.0), 1.0);
        assert_eq!(stacks(None, Status::Chilled, 2.0), 2.0);
    }

    #[test]
    fn a_rain_sends_a_bolt_for_every_three_drops() {
        assert_eq!(bolts_of(10), 4);
        assert_eq!(bolts_of(3), 1);
        assert_eq!(bolts_of(1), 1);
        assert_eq!(bolts_of(0), 1);
    }

    /// A stand-in weather module: remembers what it was told.
    #[derive(Resource, Default)]
    struct Told {
        preset: String,
        auto: bool,
        over_s: f64,
        strikes: Vec<[f64; 3]>,
    }

    fn app_with_weather() -> App {
        let mut app = App::new();
        app.insert_resource(Told {
            preset: "partly_cloudy".into(),
            auto: true,
            ..Told::default()
        });
        register(&mut app);
        app.register_api("weather.get", "", "{}", |world, _| {
            let t = world.resource::<Told>();
            Ok(json!({ "target": t.preset, "auto": t.auto }))
        })
        .register_api("weather.set", "", "{}", |world, args| {
            let mut t = world.resource_mut::<Told>();
            t.preset = args["preset"].as_str().unwrap_or_default().to_string();
            t.auto = args["auto"].as_bool().unwrap_or(t.auto);
            t.over_s = args["transition_s"].as_f64().unwrap_or(0.0);
            Ok(json!({}))
        })
        .register_api("weather.lightning", "", "{}", |world, args| {
            let at = &args["at"];
            let p = [0, 1, 2].map(|i| at[i].as_f64().unwrap_or(0.0));
            world.resource_mut::<Told>().strikes.push(p);
            Ok(json!({ "queued": true }))
        });
        app
    }

    #[test]
    fn a_working_takes_the_sky_and_gives_back_the_weather_it_found() {
        let mut app = app_with_weather();
        let world = &mut app.world;
        world.resource_mut::<Sky>().asks.push(Ask::Call {
            calling: Calling::Storm,
            caster: None,
            secs: 90.0,
        });
        ask_weather(world);
        {
            let t = world.resource::<Told>();
            assert_eq!(t.preset, "storm");
            assert!(!t.auto);
            assert_eq!(t.over_s, FRONT_SECS as f64);
        }
        let w = world.resource::<Sky>().working.clone().unwrap();
        assert_eq!(w.calling, Calling::Storm);
        assert_eq!(w.before, Some(("partly_cloudy".to_string(), true)));
        assert_eq!(w.left_s, 90.0);

        // Clear skies laid over the storm: the memory stays the weather before both.
        world.resource_mut::<Sky>().asks.push(Ask::Call {
            calling: Calling::Clear,
            caster: None,
            secs: 30.0,
        });
        ask_weather(world);
        assert_eq!(world.resource::<Told>().preset, "clear");
        let w = world.resource::<Sky>().working.clone().unwrap();
        assert_eq!(w.before, Some(("partly_cloudy".to_string(), true)));

        // Letting go gives it back, slowly, and the weather chooses for itself again.
        world.resource_mut::<Sky>().asks.push(Ask::LetGo);
        ask_weather(world);
        let t = world.resource::<Told>();
        assert_eq!(t.preset, "partly_cloudy");
        assert!(t.auto);
        assert_eq!(t.over_s, LETGO_SECS as f64);
        assert!(world.resource::<Sky>().working.is_none());
    }

    #[test]
    fn the_sky_api_calls_describes_and_lets_go() {
        let mut app = app_with_weather();
        let world = &mut app.world;
        let said = call_api(world, "magic.sky", json!({ "call": "fog", "secs": 60 })).unwrap();
        assert_eq!(said["working"]["calling"], "fog");
        assert_eq!(said["working"]["before"], "partly_cloudy");
        assert_eq!(world.resource::<Told>().preset, "fog");
        let said = call_api(world, "magic.sky", json!({ "call": "none" })).unwrap();
        assert!(said["working"].is_null());
        assert_eq!(world.resource::<Told>().preset, "partly_cloudy");
        assert!(call_api(world, "magic.sky", json!({ "call": "frogs" })).is_err());
        // A strike asked of the weather goes where it was asked.
        world
            .resource_mut::<Sky>()
            .asks
            .push(Ask::Strike(DVec3::new(3.0, 0.0, -4.0)));
        ask_weather(world);
        assert_eq!(world.resource::<Told>().strikes, vec![[3.0, 0.0, -4.0]]);
    }

    /// A stand-in for the weather module's own settings: one front time for every change.
    #[derive(Resource, Default, Serialize, Deserialize)]
    #[serde(default)]
    struct Weather {
        transition_s: f32,
    }

    #[test]
    fn the_weather_gets_its_own_front_time_back() {
        let mut app = app_with_weather();
        app.register_resource::<Weather>("A stand-in for the weather module's settings.");
        app.insert_resource(Weather {
            transition_s: 600.0,
        });
        let world = &mut app.world;
        world.resource_mut::<Sky>().asks.push(Ask::Call {
            calling: Calling::Storm,
            caster: None,
            secs: 90.0,
        });
        ask_weather(world);
        // Remembered as the storm's front sets out (the module would hold 8 s by now) ...
        assert_eq!(
            world.resource::<Sky>().front_back,
            Some((FRONT_BACK_SECS, 600.0))
        );
        world.resource_mut::<Weather>().transition_s = FRONT_SECS;
        // ... kept through a second working laid over the first within the moment ...
        world.resource_mut::<Sky>().asks.push(Ask::Call {
            calling: Calling::Clear,
            caster: None,
            secs: 30.0,
        });
        ask_weather(world);
        assert_eq!(
            world.resource::<Sky>().front_back,
            Some((FRONT_BACK_SECS, 600.0))
        );
        // ... and given back.
        world.resource_mut::<Sky>().asks.push(Ask::Front(600.0));
        ask_weather(world);
        assert_eq!(world.resource::<Weather>().transition_s, 600.0);
    }
}
