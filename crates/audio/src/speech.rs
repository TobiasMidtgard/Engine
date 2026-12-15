//! People heard saying their lines: every [`SpokenLine`] is voiced at the speaker's mouth on
//! the voice bus (which ducks music, ambience and the world under it), and what the listener
//! can hear goes into [`Subtitles`] for the UI.
//!
//! * A recorded or generated voice is played when one exists for the line:
//!   `<asset root>/voices/<line_id>.ogg`, the id's `:` read as folders
//!   (`valley/ostrow.yarn:Start:line1` → `voices/valley/ostrow.yarn/Start/line1.ogg`).
//! * Otherwise a STAND-IN voice says it ([`crate::babble`]: a murmur in the speaker's register
//!   that follows the text's rhythm and intonation), until the owner decides on voices;
//!   `AudioSettings::stand_in_voices` turns it off. Speakers are cast in
//!   `<asset root>/audio/voices.json` (`{"voices": {"<speaker name>": {pitch_hz, formant,
//!   breath, rate, range, rough}}}`, [`VoiceLibrary`]); anyone not cast gets a voice picked from
//!   their name.
//! * A line's run cuts its previous line short; a speaker's new line cuts their last; at most two
//!   barks at once, and barks farther than [`BARK_RANGE_M`] are not voiced or shown.
//! * The voice sets [`Speaking::duration`] (so mouths and the conversation runner keep time
//!   with it), and [`HeardLine::loudness`] falls off with distance and shut doors.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;

use engine_core::math::{DVec3, Vec3};
use engine_core::prelude::*;
use engine_world::{HeardLine, LineKind, Speaking, SpokenLine, Subtitles};

use crate::babble::{Babble, VoiceProfile};
use crate::stream::OggStream;
use crate::{Audio, AudioSettings, Bus, Clock, PlayOptions, VoiceId};

/// Barks farther than this are not voiced or subtitled, meters.
pub const BARK_RANGE_M: f64 = 30.0;
/// Barks at once; the oldest gives way.
pub const MAX_BARKS: usize = 2;
/// Height of a speaker's mouth above their origin, meters.
const MOUTH_M: f64 = 1.6;
/// Barks quieter than this at the listener are not subtitled.
const SUBTITLE_FLOOR: f32 = 0.12;
/// Stand-in voices sit a little under where a recorded voice would.
const STAND_IN_DB: f32 = -3.0;

/// The voices: who sounds how (cast in `audio/voices.json`), and where recorded lines are.
#[derive(Resource, Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct VoiceLibrary {
    /// Stand-in voice per speaker name.
    pub voices: HashMap<String, VoiceProfile>,
    /// Folder of recorded lines (`<asset root>/voices`); empty: none.
    pub folder: PathBuf,
}

impl VoiceLibrary {
    /// The voice for a speaker: cast, or picked from the name.
    pub fn profile(&self, name: &str) -> VoiceProfile {
        self.voices
            .get(name)
            .copied()
            .unwrap_or_else(|| VoiceProfile::from_name(name))
    }

    /// The voice for a speaker whose look is known: cast, or picked from the name in the
    /// register their sex and age call for.
    /// `look` is (sex 0 female .. 1 male, age in years), from [`look_of`].
    pub fn profile_for(&self, name: &str, look: Option<(f32, f32)>) -> VoiceProfile {
        match (self.voices.get(name), look) {
            (Some(v), _) => *v,
            (None, Some((sex, age))) => VoiceProfile::from_look(name, sex, age),
            (None, None) => VoiceProfile::from_name(name),
        }
    }

    /// Where a line's recording would be.
    pub fn line_path(&self, line_id: &str) -> Option<PathBuf> {
        if line_id.is_empty() || self.folder.as_os_str().is_empty() {
            return None;
        }
        let mut p = self.folder.clone();
        for part in line_id.split([':', '/']) {
            // Never leave the folder.
            if part.is_empty() || part == ".." || part == "." || part.contains('\\') {
                return None;
            }
            p.push(part);
        }
        p.set_extension(match p.extension() {
            Some(e) => format!("{}.ogg", e.to_string_lossy()),
            None => "ogg".into(),
        });
        Some(p)
    }
}

/// Who looks how, for picking voices.
pub(crate) type Looks<'w, 's> = Query<
    'w,
    's,
    (
        Option<&'static engine_world::Appearance>,
        Option<&'static engine_world::AppearanceRequest>,
    ),
>;

/// Someone's sex (0 female .. 1 male) and age, years: from their look, or from what was asked
/// of the character module while it has not dressed them yet.
pub(crate) fn look_of(looks: &Looks, e: Entity) -> Option<(f32, f32)> {
    match looks.get(e).ok()? {
        (Some(a), _) => Some((a.sex, a.age)),
        (None, Some(r)) => r
            .sex
            .map(|sex| (sex, r.age.map_or(35.0, |[lo, hi]| 0.5 * (lo + hi)))),
        (None, None) => None,
    }
}

/// Read the cast at startup.
pub(crate) fn load_voices(
    mut library: ResMut<VoiceLibrary>,
    assets: Option<Res<engine_assets::AssetServer>>,
) {
    let root = assets
        .map(|a| a.root())
        .unwrap_or_else(|| PathBuf::from("assets"));
    library.folder = root.join("voices");
    let path = root.join("audio/voices.json");
    let Ok(text) = std::fs::read_to_string(&path) else {
        return;
    };
    #[derive(Deserialize)]
    struct File {
        #[serde(default)]
        voices: HashMap<String, VoiceProfile>,
    }
    match serde_json::from_str::<File>(&text) {
        Ok(f) => library.voices.extend(f.voices),
        Err(e) => engine_core::log::warn!("audio: {}: {e}", path.display()),
    }
}

struct Active {
    id: VoiceId,
    run: u64,
    speaker: Option<Entity>,
    speaker_name: String,
    text: String,
    kind: LineKind,
    started: f64,
    secs: f32,
    at: Option<DVec3>,
    ref_m: f32,
}

#[derive(Default)]
pub(crate) struct SpeechState {
    lines: Vec<Active>,
    /// Speakers whose `Speaking::duration` waits for the voice's length (it is inserted a
    /// frame after the line).
    durations: Vec<(Entity, String, f32, f64)>,
    shown: Vec<(u64, String)>,
}

/// How a kind of line carries: full volume within the first, silent past the second, and its
/// room reverb send.
fn carry(kind: LineKind) -> (f32, f32, f32) {
    match kind {
        LineKind::Conversation => (1.5, 45.0, 0.15),
        LineKind::Bark => (1.2, BARK_RANGE_M as f32 + 5.0, 0.3),
        LineKind::Shout => (4.0, 120.0, 0.35),
        LineKind::Narration => (1.0, 1.0, 0.0),
    }
}

/// A line that is wholly a stage direction ("*coughs*"): what is done, lower case.
fn stage_direction(text: &str) -> Option<String> {
    let t = text.trim();
    (t.len() > 2 && t.starts_with('*') && t.ends_with('*'))
        .then(|| t[1..t.len() - 1].trim().to_lowercase())
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn speak_lines(
    mut audio: ResMut<Audio>,
    settings: Res<AudioSettings>,
    library: Res<VoiceLibrary>,
    time: Res<Time>,
    mut said: MessageReader<SpokenLine>,
    places: Query<&GlobalTransform>,
    looks: Looks,
    mut speaking: Query<&mut Speaking>,
    mut subtitles: ResMut<Subtitles>,
    mut recordings: ResMut<crate::recordings::Recordings>,
    mut state: Local<SpeechState>,
) {
    let now = time.real_elapsed_secs_f64();
    let listener = audio.listener_position();
    let fs = audio.sample_rate();
    for line in said.read() {
        let at = match line.kind {
            LineKind::Narration => None,
            _ => line
                .speaker
                .and_then(|e| places.get(e).ok())
                .map(|t| t.translation() + DVec3::Y * MOUTH_M),
        };
        // Cut what this line replaces.
        state.lines.retain(|a| {
            let replaced = (line.run != 0 && a.run == line.run)
                || (line.speaker.is_some() && a.speaker == line.speaker);
            if replaced {
                audio.stop(a.id, 0.08);
            }
            !replaced
        });
        if line.kind == LineKind::Bark {
            if at.is_some_and(|p| p.distance(listener) > BARK_RANGE_M) {
                continue;
            }
            let barks = state
                .lines
                .iter()
                .filter(|a| a.kind == LineKind::Bark)
                .count();
            if barks >= MAX_BARKS
                && let Some(i) = state.lines.iter().position(|a| a.kind == LineKind::Bark)
            {
                audio.stop(state.lines[i].id, 0.15);
                state.lines.remove(i);
            }
        }
        let (ref_m, max_m, send) = carry(line.kind);
        let mut opts = match at {
            Some(p) => PlayOptions::at(p)
                .range(ref_m, max_m)
                .reverb(send)
                .no_propagation_delay(),
            None => PlayOptions::ui().reverb(0.0),
        }
        .bus(Bus::Voice)
        .clock(Clock::Real(1.0));
        if let Some(e) = line.speaker
            && at.is_some()
        {
            opts = opts.follow(e);
        }
        let mut secs = line.duration();
        let mut id = VoiceId::NONE;
        let recording = library
            .line_path(&line.line_id)
            .and_then(|p| std::fs::read(p).ok())
            .and_then(|b| {
                let bytes: Arc<[u8]> = b.into();
                let len = OggStream::duration(&bytes);
                OggStream::new(bytes).ok().map(|s| (s, len))
            });
        if audio.is_running() {
            if let Some((sound, len)) = recording {
                let rate = sound.sample_rate() as f32 / fs.max(1.0);
                id = audio.play(sound, opts.pitch(rate));
                if len > 0.0 {
                    secs = len;
                }
            } else if let Some(act) = stage_direction(&line.text) {
                // "*coughs*" is done, not said.
                if act.contains("cough") {
                    let seed = (now * 1000.0) as u64 ^ line.run;
                    let mut f = crate::foley::Foley::new(fs, crate::dsp::Noise::new(seed | 1));
                    let mut rec = crate::belongings::Rec {
                        recordings: &mut recordings,
                        wait: audio.is_offline(),
                        rng: crate::dsp::Noise::new(seed ^ 0xC0),
                    };
                    let f = if rec.take(&mut f, "cough", 0.0, 0.04, 1.4) {
                        f.last(1.5);
                        f
                    } else {
                        crate::troubles::cough(fs, seed, 0.6)
                    };
                    id = audio.play(f, opts);
                    secs = 0.9;
                }
            } else if settings.stand_in_voices && !line.text.trim().is_empty() {
                let look = line.speaker.and_then(|e| look_of(&looks, e));
                let profile = library.profile_for(&line.speaker_name, look);
                let voice = Babble::new(fs, &line.text, profile, &line.mood, 0);
                secs = voice.secs();
                id = audio.play(voice, opts.gain_db(STAND_IN_DB));
            }
        }
        if let Some(e) = line.speaker
            && (secs - line.duration()).abs() > 0.05
        {
            state.durations.retain(|(x, ..)| *x != e);
            state
                .durations
                .push((e, line.text.clone(), secs, now + 1.0));
        }
        state.lines.push(Active {
            id,
            run: line.run,
            speaker: line.speaker,
            speaker_name: line.speaker_name.clone(),
            text: line.text.clone(),
            kind: line.kind,
            started: now,
            secs,
            at,
            ref_m,
        });
    }

    // Mouths keep time with the voice.
    state
        .durations
        .retain(|(e, text, secs, until)| match speaking.get_mut(*e) {
            Ok(mut s) if s.text == *text => {
                s.duration = *secs;
                false
            }
            // Not inserted yet (it comes a frame after the line): try again for a while.
            _ => now < *until,
        });

    // Lines end with their voice (or their time, when unvoiced).
    state.lines.retain(|a| {
        let voiced = !a.id.is_none() && audio.is_playing(a.id);
        voiced || now < a.started + a.secs as f64 + 0.05 && a.id.is_none()
    });

    // What the listener hears.
    let mut heard = Vec::with_capacity(state.lines.len());
    for a in &state.lines {
        let at = a
            .speaker
            .filter(|_| a.at.is_some())
            .and_then(|e| places.get(e).ok())
            .map(|t| t.translation() + DVec3::Y * MOUTH_M)
            .or(a.at);
        let (loudness, direction) = match at {
            Some(p) => {
                let d = p.distance(listener) as f32;
                let r = a.ref_m;
                let occlusion = audio.live.get(&a.id).map_or(0.0, |l| l.occlusion);
                let g = r / (r + (d - r).max(0.0)) * crate::dsp::db(-15.0 * occlusion);
                let dir = (p - listener).as_vec3().normalize_or_zero();
                (g.clamp(0.0, 1.0), dir)
            }
            None => (1.0, Vec3::ZERO),
        };
        if a.kind == LineKind::Bark && loudness < SUBTITLE_FLOOR {
            continue;
        }
        heard.push(HeardLine {
            run: a.run,
            speaker: a.speaker,
            speaker_name: a.speaker_name.clone(),
            text: a.text.clone(),
            kind: a.kind,
            age_s: (now - a.started) as f32,
            secs: a.secs,
            loudness,
            direction,
        });
    }
    let shown: Vec<(u64, String)> = heard.iter().map(|h| (h.run, h.text.clone())).collect();
    if shown != state.shown || !heard.is_empty() || !subtitles.lines.is_empty() {
        let changed = shown != state.shown;
        subtitles.lines = heard;
        if changed {
            subtitles.version += 1;
            state.shown = shown;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn line_ids_map_to_files_inside_the_voices_folder() {
        let lib = VoiceLibrary {
            folder: PathBuf::from("assets/voices"),
            ..Default::default()
        };
        assert_eq!(
            lib.line_path("valley/ostrow.yarn:Start:line1"),
            Some(PathBuf::from(
                "assets/voices/valley/ostrow.yarn/Start/line1.ogg"
            ))
        );
        assert_eq!(lib.line_path("../../etc:passwd"), None);
        assert_eq!(lib.line_path(""), None);
        assert_eq!(
            lib.profile("Nobody Cast"),
            VoiceProfile::from_name("Nobody Cast")
        );
    }

    #[test]
    fn the_cast_wins_then_the_look_then_the_name() {
        let mut lib = VoiceLibrary::default();
        let cast = VoiceProfile {
            pitch_hz: 99.0,
            ..Default::default()
        };
        lib.voices.insert("Ostrow".into(), cast);
        assert_eq!(lib.profile_for("Ostrow", Some((0.0, 30.0))), cast);
        assert!(lib.profile_for("Wenna Kell", Some((0.0, 48.0))).pitch_hz > 160.0);
        assert_eq!(
            lib.profile_for("Wenna Kell", None),
            VoiceProfile::from_name("Wenna Kell")
        );
    }
}

#[cfg(test)]
mod stage_tests {
    use super::stage_direction;

    #[test]
    fn a_stage_direction_is_done_not_said() {
        assert_eq!(stage_direction(" *Coughs* ").as_deref(), Some("coughs"));
        assert_eq!(stage_direction("Good *day* to you"), None);
        assert_eq!(stage_direction("**"), None);
    }
}
