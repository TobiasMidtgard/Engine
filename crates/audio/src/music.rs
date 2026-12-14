//! Music that follows the game: dawn, the village by day, the night road, a fight, a sad
//! moment, and the band playing in the tavern (heard in the room, and through its door from
//! the street).
//!
//! The game names a library (`AudioSettings::music_library`, e.g. `"audio/music.json"` under
//! the asset root; empty plays no music). It lists the tracks with their moods, and how moods
//! are picked:
//!
//! 1. a script's choice (`audio.music {"mood": "sorrow"}`, until cleared),
//! 2. a fight: an attack or a blow within [`FIGHT_RANGE_M`] of the listener starts it, and it
//!    ends [`FIGHT_HOLD_S`] after the last,
//! 3. a big fire near (a burning building),
//!    then silence while music made in the world is heard (a dance's band, a singing room),
//! 4. the room the listener is in (`rooms`, matched on the [`engine_world::Room`] name),
//! 5. a [`MusicZone`] the game placed (the road, the caravanserai),
//! 6. the time of day from [`engine_world::GameClock`] (`hours`),
//! 7. the library's `default` mood (a game with no clock).
//!
//! Like Skyrim's and Kingdom Come's scores it switches between whole tracks rather than
//! re-orchestrating: a calm change crossfades over [`CALM_FADE_S`], a fight cuts in within a
//! second and leaves through a fade and a silence, and between calm tracks there is silence
//! (`silence_s` per mood), never the same track twice running. Rooms with a `band` have their
//! own music played *in* them, placed at the room's middle on the world bus, so it echoes in
//! the room, muffles behind the door, and fades as you walk off; while the listener is in such
//! a room the score is silent.
//!
//! A story moment can have a sting (`stings`, by [`StoryEvent`] kind): a short piece played
//! over everything on the music bus, the score making way for it, as when a barrow is found
//! (`dungeon_entered`) or its lord is beaten (`dungeon_cleared`, which also ends the fight's
//! music). The silence after it is the mood's own, so the moment is let ring.
//!
//! Tracks are fetched files (`fetched/...`, assets/manifests/audio.toml); missing ones are
//! skipped, so without them there is simply no music.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use crossbeam_channel::{Receiver, Sender, unbounded};
use engine_core::math::{DVec3, Vec3};
use engine_core::prelude::*;
use engine_world::{
    AttackEvent, BurnState, Combustible, DamageEvent, DamageKind, GameClock, Indoors, StoryEvent,
    hour_in,
};
use serde_json::json;

use crate::dsp::Noise;
use crate::stream::OggStream;
use crate::{Audio, AudioSettings, Bus, Clock, PlayOptions, VoiceId};

/// Attacks and blows this close to the listener start the fight music, meters.
pub const FIGHT_RANGE_M: f64 = 40.0;
/// The fight music holds this long after the last attack or blow, seconds.
pub const FIGHT_HOLD_S: f64 = 8.0;
/// Calm-to-calm crossfade, seconds.
pub const CALM_FADE_S: f32 = 6.0;
/// A burning thing with this much fuel near the listener is a fire worth music, kg.
const BIG_FIRE_KG: f32 = 150.0;
const FIRE_RANGE_M: f64 = 60.0;

/// One piece of music.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Track {
    /// Under the asset root: `fetched/audio/music/dawn/x.ogg`.
    pub file: String,
    pub moods: Vec<String>,
    pub gain_db: f32,
    /// Loop between these seconds (`[start, end]`, end 0 = the file's end); none plays once.
    #[serde(rename = "loop")]
    pub looping: Option<[f32; 2]>,
    /// For the credits screen.
    pub credit: String,
}

/// A room whose name contains `name` sets the mood; with `band`, music plays in the room.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct RoomMusic {
    #[serde(rename = "match")]
    pub name: String,
    /// The score's mood in the room (empty: silence).
    pub mood: String,
    /// Music played in the room by someone there: a mood whose tracks play at the room.
    pub band: String,
}

/// The sting for a story moment: one of the tracks of `mood` played over everything.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Sting {
    pub mood: String,
    /// The moment ends a fight (a boss beaten): its music stops for the sting.
    pub ends_fight: bool,
}

/// A sting not played this long after its moment is dropped (its track did not load), seconds.
const STING_WAIT_S: f64 = 3.0;

/// A stretch of the day and its mood (wraps past midnight when `to` < `from`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Hours {
    pub from: f64,
    pub to: f64,
    pub mood: String,
}

/// The game's music: tracks and when to play them.
#[derive(Resource, Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct MusicLibrary {
    pub tracks: Vec<Track>,
    pub rooms: Vec<RoomMusic>,
    pub hours: Vec<Hours>,
    /// Silence between tracks per mood, `[min, max]` seconds (missing: 20..60).
    pub silence_s: HashMap<String, [f32; 2]>,
    /// A mood with no tracks plays this one's instead (`"danger": "fight"`).
    pub fallback: HashMap<String, String>,
    /// The mood of a fight and of a big fire (empty: none).
    pub fight: String,
    pub fire: String,
    /// The mood when nothing else picks one (a game with no clock, like a city builder's).
    pub default: String,
    /// Stings by story event kind (`"dungeon_cleared": {"mood": "cleared"}`).
    pub stings: HashMap<String, Sting>,
}

impl MusicLibrary {
    fn tracks_for(&self, mood: &str) -> Vec<usize> {
        let mut mood = mood.to_string();
        for _ in 0..4 {
            let t: Vec<usize> = (0..self.tracks.len())
                .filter(|&i| self.tracks[i].moods.contains(&mood))
                .collect();
            if !t.is_empty() {
                return t;
            }
            match self.fallback.get(&mood) {
                Some(f) => mood = f.clone(),
                None => break,
            }
        }
        Vec::new()
    }

    /// The rule for a room: the first whose `match` is in its name.
    pub fn room_rule(&self, room: &str) -> Option<&RoomMusic> {
        self.rooms
            .iter()
            .find(|m| !m.name.is_empty() && room.contains(&m.name))
    }

    fn silence(&self, mood: &str) -> [f32; 2] {
        self.silence_s.get(mood).copied().unwrap_or([20.0, 60.0])
    }
}

/// An area with its own music (the road out of the village, the caravanserai): inside the box
/// (`half_extents`, entity axes) the mood is `mood`. Highest `priority` wins.
#[derive(Component, Debug, Clone, PartialEq, Serialize, Deserialize)]
#[require(Transform)]
#[serde(default)]
pub struct MusicZone {
    pub half_extents: Vec3,
    pub mood: String,
    pub priority: i32,
}

impl Default for MusicZone {
    fn default() -> Self {
        Self {
            half_extents: Vec3::splat(50.0),
            mood: String::new(),
            priority: 0,
        }
    }
}

/// A mood set by a script, over everything but nothing (`audio.music`).
#[derive(Resource, Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct MusicOverride {
    pub mood: Option<String>,
}

/// When music made in the world (a dance's band, a singing room) was last heard (real
/// seconds): the score makes way for it, as it does for a band in a room.
#[derive(Resource, Debug, Clone, Default)]
pub struct LiveMusic {
    pub heard: f64,
}

/// What the music is doing now (read-only; for debugging and the evidence page).
#[derive(Resource, Debug, Clone, Default, Serialize)]
pub struct MusicState {
    pub mood: String,
    pub why: String,
    pub track: String,
    pub band: String,
    /// Seconds of silence left before the next track (0 while one plays).
    pub resting_s: f32,
    /// The sting playing (its file), if any.
    pub sting: String,
}

struct Loaded {
    index: usize,
    bytes: Option<Arc<[u8]>>,
}

struct Playing {
    id: VoiceId,
    track: usize,
    mood: String,
}

struct Band {
    id: VoiceId,
    room: String,
    track: usize,
}

pub(crate) struct Director {
    rng: Noise,
    root: PathBuf,
    loaded_path: String,
    tx: Sender<Loaded>,
    rx: Receiver<Loaded>,
    cache: HashMap<usize, Option<Arc<[u8]>>>,
    loading: Vec<usize>,
    playing: Option<Playing>,
    /// Played last per mood (never twice running).
    last: HashMap<String, usize>,
    rest_until: f64,
    mood: String,
    last_fight: f64,
    band: Option<Band>,
    next_look: f64,
    /// A sting asked for (its mood, when) and the one playing (its voice, track).
    pending_sting: Option<(String, f64)>,
    sting: Option<(VoiceId, usize)>,
    /// A sting ended the fight: its music cuts rather than fades.
    cut_fight: bool,
}

impl Default for Director {
    fn default() -> Self {
        let (tx, rx) = unbounded();
        Self {
            rng: Noise::new(0x006d_7573_6963),
            root: PathBuf::new(),
            loaded_path: String::new(),
            tx,
            rx,
            cache: HashMap::new(),
            loading: Vec::new(),
            playing: None,
            last: HashMap::new(),
            rest_until: 0.0,
            mood: String::new(),
            last_fight: f64::NEG_INFINITY,
            band: None,
            next_look: 0.0,
            pending_sting: None,
            sting: None,
            cut_fight: false,
        }
    }
}

impl Director {
    /// The track's bytes if loaded; starts loading it on a worker otherwise.
    fn bytes(&mut self, lib: &MusicLibrary, i: usize) -> Option<Option<Arc<[u8]>>> {
        while let Ok(l) = self.rx.try_recv() {
            self.loading.retain(|x| *x != l.index);
            if l.bytes.is_none() {
                engine_core::log::info!(
                    "audio: music {} is not fetched (cargo run -p fetch-assets -- audio)",
                    lib.tracks.get(l.index).map_or("", |t| t.file.as_str())
                );
            }
            self.cache.insert(l.index, l.bytes);
        }
        if let Some(b) = self.cache.get(&i) {
            return Some(b.clone());
        }
        if !self.loading.contains(&i) {
            self.loading.push(i);
            let path = self.root.join(&lib.tracks[i].file);
            let tx = self.tx.clone();
            let _ = std::thread::Builder::new()
                .name("audio music load".into())
                .spawn(move || {
                    let bytes = std::fs::read(path).ok().map(Arc::<[u8]>::from);
                    let _ = tx.send(Loaded { index: i, bytes });
                });
        }
        None
    }

    /// A track for `mood` that isn't the one played last, among those that load.
    fn pick(&mut self, lib: &MusicLibrary, mood: &str) -> Option<usize> {
        let mut choices: Vec<usize> = lib
            .tracks_for(mood)
            .into_iter()
            .filter(|i| !matches!(self.cache.get(i), Some(None)))
            .collect();
        if choices.len() > 1
            && let Some(last) = self.last.get(mood)
        {
            choices.retain(|i| i != last);
        }
        if choices.is_empty() {
            return None;
        }
        let k = (self.rng.uniform() * choices.len() as f32) as usize;
        Some(choices[k.min(choices.len() - 1)])
    }
}

fn open(lib: &MusicLibrary, i: usize, bytes: Arc<[u8]>) -> Option<OggStream> {
    let t = &lib.tracks[i];
    let s = OggStream::new(bytes).ok()?;
    Some(match t.looping {
        Some([a, b]) => s.looping(a, b),
        None => s,
    })
}

/// Read the library file named by the settings (when it changes).
fn load_library(root: &Path, file: &str) -> MusicLibrary {
    if file.is_empty() {
        return MusicLibrary::default();
    }
    let path = root.join(file);
    match std::fs::read_to_string(&path)
        .map_err(|e| e.to_string())
        .and_then(|t| serde_json::from_str::<MusicLibrary>(&t).map_err(|e| e.to_string()))
    {
        Ok(lib) => lib,
        Err(e) => {
            engine_core::log::warn!("audio: music library {}: {e}", path.display());
            MusicLibrary::default()
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn direct_music(
    mut audio: ResMut<Audio>,
    settings: Res<AudioSettings>,
    mut library: ResMut<MusicLibrary>,
    over: Res<MusicOverride>,
    mut state: ResMut<MusicState>,
    time: Res<Time>,
    clock: Option<Res<GameClock>>,
    live: Res<LiveMusic>,
    indoors: Option<Res<Indoors>>,
    zones: Query<(&GlobalTransform, &MusicZone)>,
    places: Query<&GlobalTransform>,
    fires: Query<(&GlobalTransform, &Combustible)>,
    (mut attacks, mut blows, mut stories): (
        MessageReader<AttackEvent>,
        MessageReader<DamageEvent>,
        MessageReader<StoryEvent>,
    ),
    assets: Option<Res<engine_assets::AssetServer>>,
    mut d: Local<Director>,
) {
    let now = time.real_elapsed_secs_f64();
    let listener = audio.listener_position();
    // Fights near the listener (read every frame so none are missed).
    let near = |p: DVec3| p.distance(listener) < FIGHT_RANGE_M;
    for a in attacks.read() {
        let at = |e: Entity| places.get(e).ok().map(|t| t.translation());
        if at(a.attacker).is_some_and(near) || a.target.and_then(at).is_some_and(near) {
            d.last_fight = now;
        }
    }
    for b in blows.read() {
        let combat = matches!(
            b.kind,
            DamageKind::Blunt | DamageKind::Slash | DamageKind::Pierce | DamageKind::Ballistic
        );
        if combat && b.amount > 0.0 && near(b.point) {
            d.last_fight = now;
        }
    }
    // Story moments with a sting (after the blows: the boss's last blow lands with it).
    for e in stories.read() {
        if let Some(s) = library.stings.get(&e.kind) {
            d.pending_sting = Some((s.mood.clone(), now));
            if s.ends_fight && d.last_fight > f64::NEG_INFINITY {
                d.last_fight = f64::NEG_INFINITY;
                d.cut_fight = true;
            }
        }
    }
    if settings.music_library != d.loaded_path {
        d.loaded_path = settings.music_library.clone();
        let root = assets
            .as_ref()
            .map(|a| a.root())
            .unwrap_or_else(|| PathBuf::from("assets"));
        *library = load_library(&root, &settings.music_library);
        d.root = root;
        d.cache.clear();
    }
    if !audio.is_running() || library.tracks.is_empty() {
        return;
    }
    // Four looks a second are plenty for moods (a fight still cuts in within a quarter).
    if now < d.next_look {
        return;
    }
    d.next_look = now + 0.25;

    // --- the mood
    let room = indoors.as_deref().and_then(|i| i.room_at(listener));
    let room_rule = room.and_then(|r| library.room_rule(&r.name));
    let fire_near = !library.fire.is_empty()
        && fires.iter().any(|(t, c)| {
            c.state == BurnState::Burning
                && c.fuel_kg >= BIG_FIRE_KG
                && t.translation().distance(listener) < FIRE_RANGE_M
        });
    let zone = zones
        .iter()
        .filter(|(t, z)| {
            let local = t.rotation().inverse() * (listener - t.translation()).as_vec3();
            (local.abs() - z.half_extents).max_element() <= 0.0
        })
        .max_by_key(|(_, z)| z.priority)
        .map(|(_, z)| z.mood.clone());
    let hour = clock.as_deref().map(|c| c.hour());
    let (mood, why) = if let Some(m) = &over.mood {
        (m.clone(), "script")
    } else if !library.fight.is_empty() && now - d.last_fight < FIGHT_HOLD_S {
        (library.fight.clone(), "fight")
    } else if fire_near {
        (library.fire.clone(), "fire")
    } else if now - live.heard < 1.0 {
        (String::new(), "live music")
    } else if let Some(r) = room_rule {
        (r.mood.clone(), "room")
    } else if let Some(z) = zone {
        (z, "zone")
    } else if let Some(h) = hour
        && let Some(x) = library.hours.iter().find(|x| hour_in(h, x.from, x.to))
    {
        (x.mood.clone(), "hour")
    } else if !library.default.is_empty() {
        (library.default.clone(), "default")
    } else {
        (String::new(), "none")
    };

    // --- the score
    if mood != d.mood {
        let was_fight = d.mood == library.fight && !library.fight.is_empty();
        let to_fight = why == "fight";
        if let Some(p) = d.playing.take() {
            let fade = if to_fight || (was_fight && d.cut_fight) {
                1.0
            } else if was_fight {
                4.0
            } else {
                CALM_FADE_S
            };
            audio.stop(p.id, fade);
        }
        // After a fight, a breath of silence before the calm music comes back; a calm change
        // crossfades straight into the next mood's music.
        d.rest_until = if was_fight {
            now + d.rng.range(10.0, 18.0) as f64
        } else {
            now + 1.0
        };
        d.mood = mood.clone();
        d.cut_fight = false;
    }
    if let Some(p) = &d.playing
        && !audio.is_playing(p.id)
    {
        let [a, b] = library.silence(&p.mood);
        d.rest_until = now + d.rng.range(a, b.max(a)) as f64;
        d.playing = None;
    }
    // --- stings: kept loaded (they must come on the moment), played over the score
    let sting_tracks: Vec<usize> = library
        .stings
        .values()
        .flat_map(|s| library.tracks_for(&s.mood))
        .collect();
    for &i in &sting_tracks {
        let _ = d.bytes(&library, i);
    }
    if let Some((_, at)) = &d.pending_sting
        && now - *at > STING_WAIT_S
    {
        d.pending_sting = None;
    }
    if let Some((sting_mood, _)) = d.pending_sting.clone()
        && let Some(i) = d.pick(&library, &sting_mood)
        && let Some(Some(bytes)) = d.bytes(&library, i)
        && let Some(sound) = open(&library, i, bytes)
    {
        d.pending_sting = None;
        let pitch = sound.sample_rate() as f32 / audio.sample_rate().max(1.0);
        let len = sound.duration_s() as f64;
        if let Some((old, _)) = d.sting.take() {
            audio.stop(old, 0.5);
        }
        let id = audio.play(
            sound,
            PlayOptions::ui()
                .bus(Bus::Music)
                .clock(Clock::Real(1.0))
                .pitch(pitch)
                .gain_db(library.tracks[i].gain_db),
        );
        if !id.is_none() {
            d.last.insert(sting_mood, i);
            d.sting = Some((id, i));
            // The score makes way, and after the sting comes the mood's silence.
            if let Some(p) = d.playing.take() {
                audio.stop(p.id, 1.2);
            }
            let [a, b] = library.silence(&d.mood);
            d.rest_until = now + len + d.rng.range(a, b.max(a)) as f64;
        }
    }
    if let Some((id, _)) = d.sting
        && !audio.is_playing(id)
    {
        d.sting = None;
    }

    // A track loading or not fetched waits (a missing one is skipped next time).
    if d.playing.is_none()
        && (d.sting.is_none() || why == "fight")
        && !mood.is_empty()
        && (now >= d.rest_until || why == "fight")
        && let Some(i) = d.pick(&library, &mood)
        && let Some(Some(bytes)) = d.bytes(&library, i)
        && let Some(sound) = open(&library, i, bytes)
    {
        let pitch = sound.sample_rate() as f32 / audio.sample_rate().max(1.0);
        let fade = if why == "fight" { 0.6 } else { 4.0 };
        let id = audio.play(
            sound,
            PlayOptions::ui()
                .bus(Bus::Music)
                .clock(Clock::Real(1.0))
                .pitch(pitch)
                .gain_db(library.tracks[i].gain_db)
                .fade_in(fade),
        );
        if !id.is_none() {
            d.last.insert(mood.clone(), i);
            d.playing = Some(Playing {
                id,
                track: i,
                mood: mood.clone(),
            });
        }
    }

    // --- the band in the room
    let band_room = indoors.as_deref().and_then(|i| {
        i.rooms
            .iter()
            .filter_map(|r| {
                let rule = library.room_rule(&r.name).filter(|m| !m.band.is_empty())?;
                let local = r.boxes.first().map(|b| b.center).unwrap_or_default();
                let c = r.to_local.inverse().transform_point3(local.as_dvec3());
                (c.distance(listener) < BAND_RANGE_M)
                    .then(|| (r.name.clone(), c, rule.band.clone()))
            })
            .min_by(|a, b| a.1.distance(listener).total_cmp(&b.1.distance(listener)))
    });
    if let Some(b) = &d.band
        && (band_room.as_ref().is_none_or(|(n, ..)| *n != b.room) || !audio.is_playing(b.id))
    {
        audio.stop(b.id, 3.0);
        d.band = None;
    }
    if d.band.is_none()
        && let Some((name, center, band_mood)) = band_room
        && let Some(i) = d.pick(&library, &band_mood)
        && let Some(Some(bytes)) = d.bytes(&library, i)
        && let Some(sound) = open(&library, i, bytes)
    {
        let pitch = sound.sample_rate() as f32 / audio.sample_rate().max(1.0);
        let id = audio.play(
            sound,
            PlayOptions::at(center)
                .range(5.0, BAND_RANGE_M as f32)
                .clock(Clock::Real(1.0))
                .pitch(pitch)
                .gain_db(library.tracks[i].gain_db - 2.0)
                .reverb(0.45)
                .no_propagation_delay()
                .fade_in(2.0),
        );
        if !id.is_none() {
            d.last.insert(band_mood, i);
            d.band = Some(Band {
                id,
                room: name,
                track: i,
            });
        }
    }

    // --- report
    state.mood = d.mood.clone();
    state.why = why.into();
    state.track = d
        .playing
        .as_ref()
        .map(|p| library.tracks[p.track].file.clone())
        .unwrap_or_default();
    state.band = d
        .band
        .as_ref()
        .map(|b| format!("{} in {}", library.tracks[b.track].file, b.room))
        .unwrap_or_default();
    state.sting = d
        .sting
        .map(|(_, i)| library.tracks[i].file.clone())
        .unwrap_or_default();
    state.resting_s = if d.playing.is_some() {
        0.0
    } else {
        (d.rest_until - now).max(0.0) as f32
    };
}

/// A band is heard this far from its room's middle, meters.
const BAND_RANGE_M: f64 = 45.0;

pub(crate) fn register(app: &mut App) {
    app.init_resource::<MusicLibrary>()
        .init_resource::<MusicOverride>()
        .init_resource::<LiveMusic>()
        .init_resource::<MusicState>()
        .register_component::<MusicZone>(
            "An area with its own music: inside the box (half_extents, entity axes) the music's \
             mood is `mood`; the highest priority wins.",
        )
        .register_api(
            "audio.music",
            "The music now (mood, why, track, the band playing in a room, silence left). \
             {\"mood\": \"sorrow\"} holds a mood until {\"mood\": null}.",
            r#"{"mood": "sorrow"}"#,
            |world, args| {
                if let Some(m) = args.get("mood") {
                    world.resource_mut::<MusicOverride>().mood = m.as_str().map(str::to_string);
                }
                let s = world.resource::<MusicState>();
                let lib = world.resource::<MusicLibrary>();
                Ok(json!({
                    "mood": s.mood, "why": s.why, "track": s.track, "band": s.band,
                    "resting_s": s.resting_s, "sting": s.sting, "tracks": lib.tracks.len(),
                }))
            },
        );
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lib() -> MusicLibrary {
        serde_json::from_str(include_str!("../../../assets/audio/music.json")).unwrap()
    }

    #[test]
    fn the_library_parses_and_every_mood_has_music() {
        let l = lib();
        assert!(l.tracks.len() >= 10);
        for mood in [
            "dawn", "village", "night", "road", "fight", "sorrow", "tavern",
        ] {
            assert!(!l.tracks_for(mood).is_empty(), "{mood}");
        }
        assert!(!l.tracks_for(&l.fire).is_empty());
        for h in 0..24 {
            assert!(
                l.hours.iter().any(|x| hour_in(h as f64, x.from, x.to)),
                "hour {h} has music"
            );
        }
        for t in &l.tracks {
            assert!(t.file.starts_with("fetched/audio/music/"), "{}", t.file);
            assert!(!t.credit.is_empty(), "{} needs its credit", t.file);
        }
    }

    #[test]
    fn the_same_track_never_plays_twice_running() {
        let l = lib();
        let mut d = Director::default();
        let n = l.tracks_for("village").len();
        assert!(n >= 2);
        for _ in 0..20 {
            let i = d.pick(&l, "village").unwrap();
            assert_ne!(d.last.get("village"), Some(&i));
            d.last.insert("village".into(), i);
        }
    }

    #[test]
    fn barrows_and_caves_have_their_own_music_and_stings_for_finding_and_clearing_them() {
        let l = lib();
        for room in ["barrow.entry", "barrow.hall", "cave.wolfden.chamber_2"] {
            assert_eq!(l.room_rule(room).map(|r| r.mood.as_str()), Some("dungeon"));
        }
        assert!(l.tracks_for("dungeon").len() >= 2);
        let found = &l.stings["dungeon_entered"];
        let cleared = &l.stings["dungeon_cleared"];
        assert!(!found.ends_fight && cleared.ends_fight);
        for s in [found, cleared] {
            assert!(l.tracks_for(&s.mood).len() >= 2, "{}", s.mood);
            assert!(l.hours.iter().all(|h| h.mood != s.mood));
        }
        // The village's cellars and inns keep theirs.
        assert_eq!(l.room_rule("inn.cellar").map(|r| r.mood.as_str()), Some(""));
        assert_eq!(
            l.room_rule("inn.taproom").map(|r| r.band.as_str()),
            Some("tavern")
        );
    }

    #[test]
    fn brightsund_plays_its_harbour_music_by_default_and_war_music_at_war() {
        let l: MusicLibrary =
            serde_json::from_str(include_str!("../../../assets/audio/brightsund_music.json"))
                .unwrap();
        assert_eq!(l.default, "harbour");
        assert!(l.tracks_for("harbour").len() >= 8);
        assert!(!l.tracks_for("war").is_empty());
        assert!(l.hours.is_empty(), "Brightsund has no clock");
        for t in &l.tracks {
            assert!(
                t.file.starts_with("fetched/audio/music/brightsund/"),
                "{}",
                t.file
            );
            assert!(!t.credit.is_empty(), "{} needs its credit", t.file);
        }
    }
}
