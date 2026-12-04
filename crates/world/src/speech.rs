//! People saying things: one line at a time, from whoever presents it (the conversation runner,
//! barks, cutscenes, the game's narration), to everyone who shows or voices it.
//!
//! * The presenter writes a [`SpokenLine`]. That is all it does.
//! * The engine puts [`Speaking`] on the speaker for as long as the line lasts and takes it off
//!   after (a new line from the same speaker replaces it). Animation moves the face, the head
//!   and the hands from it (lip sync from the text until voices exist, the mood, eye contact
//!   with [`Speaking::to`]); anyone it names, and people near, look at the speaker.
//! * Audio voices the line (a recorded or generated voice for [`SpokenLine::line_id`] when one
//!   exists), places it at the speaker, ducks music and ambience under it, may set
//!   [`Speaking::duration`] to the voice's length, and writes what the listener can hear into
//!   [`Subtitles`], which the UI draws.
//!
//! Script and console: `speech.say` writes a line, `speech.subtitles` reads what is heard.

use engine_core::prelude::*;
use serde_json::json;

/// How a line is said, for who shows it and how loud it carries.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LineKind {
    /// Said in a conversation the player is part of: close, subtitled, ducks the music.
    #[default]
    Conversation,
    /// Said in passing ("Mind the cart!"): placed in the world, subtitled only when near.
    Bark,
    /// Nobody in the world says it (a narrator, a letter read aloud).
    Narration,
    /// Shouted: carries far.
    Shout,
}

/// Characters a second when nothing says how long a line takes (an unhurried speaking pace).
pub const CHARS_PER_S: f32 = 14.0;

/// Seconds saying `text` takes at [`CHARS_PER_S`], with a short floor.
pub fn reading_time(text: &str) -> f32 {
    (text.chars().count() as f32 / CHARS_PER_S).max(0.8)
}

/// A line someone says now. Written by whoever presents it.
#[derive(Message, Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct SpokenLine {
    /// Who says it; `None` for narration.
    pub speaker: Option<Entity>,
    /// The name shown with it ("Kit Fenn").
    pub speaker_name: String,
    /// Stable id, the key of a recorded or generated voice: `"<yarn file>:<node>:<line tag>"`.
    pub line_id: String,
    /// The words as shown (lip sync reads them until voices exist).
    pub text: String,
    pub kind: LineKind,
    /// Whom it is said to (eye contact, the head turning); `None` to the room.
    pub to: Option<Entity>,
    /// A mood tag from the line (Yarn `#angry`, `#afraid`, `#sad`, `#happy`, `#pained`,
    /// `#whisper`, `#shout`); empty is neutral.
    pub mood: String,
    /// How long it is said and shown, s; 0 takes it from the text ([`reading_time`]) until a
    /// voice says otherwise.
    pub secs: f32,
    /// The conversation it belongs to: a new line of the same run cuts the last one short.
    pub run: u64,
}

impl SpokenLine {
    /// A conversation line by `speaker`, timed from its text.
    pub fn new(speaker: Entity, speaker_name: impl Into<String>, text: impl Into<String>) -> Self {
        Self {
            speaker: Some(speaker),
            speaker_name: speaker_name.into(),
            text: text.into(),
            ..Default::default()
        }
    }

    /// How long it lasts, s.
    pub fn duration(&self) -> f32 {
        if self.secs > 0.0 {
            self.secs
        } else {
            reading_time(&self.text)
        }
    }
}

/// On someone saying a line now: the line, when it began and how long it lasts. Put on and
/// taken off by the engine from [`SpokenLine`]s; Audio may lengthen `duration` to its voice.
#[derive(Component, Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Speaking {
    pub text: String,
    pub line_id: String,
    pub kind: LineKind,
    pub to: Option<Entity>,
    pub mood: String,
    pub run: u64,
    /// When it began, [`Time::elapsed_secs_f64`].
    pub started: f64,
    /// How long saying it takes, s.
    pub duration: f32,
}

impl Speaking {
    /// How far through the line, 0..1, at time `now` ([`Time::elapsed_secs_f64`]).
    pub fn progress(&self, now: f64) -> f32 {
        (((now - self.started) / self.duration.max(0.01) as f64) as f32).clamp(0.0, 1.0)
    }
}

/// A line the listener can hear now, as Audio judged it.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct HeardLine {
    pub run: u64,
    pub speaker: Option<Entity>,
    pub speaker_name: String,
    pub text: String,
    pub kind: LineKind,
    /// Seconds since it began.
    pub age_s: f32,
    /// How long it lasts, s (the voice's length when voiced).
    pub secs: f32,
    /// 0..1 at the listener after distance, walls and shut doors: far barks dim or drop.
    pub loudness: f32,
    /// From the listener toward the speaker (for an arrow when off screen); zero if none.
    pub direction: Vec3,
}

/// What the listener hears said now, written by Audio, drawn by the UI.
#[derive(Resource, Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Subtitles {
    pub lines: Vec<HeardLine>,
    /// Bumped whenever `lines` changes.
    pub version: u64,
}

/// Put [`Speaking`] on speakers for their new lines and take it off when they end.
pub fn speaking_system(
    time: Res<Time>,
    mut lines: MessageReader<SpokenLine>,
    speaking: Query<(Entity, &Speaking)>,
    mut commands: Commands,
) {
    let now = time.elapsed_secs_f64();
    let mut said = Vec::new();
    for line in lines.read() {
        let Some(e) = line.speaker else { continue };
        said.push(e);
        // The speaker may be gone by now (a line written as it despawned).
        if let Ok(mut ec) = commands.get_entity(e) {
            ec.try_insert(Speaking {
                text: line.text.clone(),
                line_id: line.line_id.clone(),
                kind: line.kind,
                to: line.to,
                mood: line.mood.clone(),
                run: line.run,
                started: now,
                duration: line.duration(),
            });
        }
    }
    for (e, s) in &speaking {
        if !said.contains(&e) && now >= s.started + s.duration as f64 {
            commands.entity(e).try_remove::<Speaking>();
        }
    }
}

pub(crate) fn register(app: &mut App) {
    app.add_message::<SpokenLine>()
        .init_resource::<Subtitles>()
        .register_component::<Speaking>(
            "Saying a line now: text, line_id, kind, to (listener), mood, run, started \
             (elapsed s), duration (s). Put on and taken off by the engine from SpokenLine.",
        )
        .register_resource::<Subtitles>(
            "The lines the listener hears now (Audio writes, UI draws): run, speaker_name, text, \
             kind, age_s, secs, loudness 0..1, direction.",
        )
        .add_systems(PostUpdate, speaking_system)
        .register_api(
            "speech.say",
            "Say a line (as the conversation runner does): speaker (entity bits, optional), \
             name, text, line_id, kind (conversation, bark, narration, shout), to (entity bits), \
             mood, secs (0 = from the text), run.",
            r#"{"speaker": 4294967301, "name": "Kit Fenn", "text": "Take it. Don't open it.", "mood": "pained"}"#,
            |world, args| {
                let entity = |key: &str| {
                    args.get(key)
                        .and_then(|v| v.as_u64())
                        .and_then(Entity::try_from_bits)
                };
                let text = args
                    .get("text")
                    .and_then(|v| v.as_str())
                    .ok_or("give the line's text")?;
                let kind = match args.get("kind") {
                    Some(k) => serde_json::from_value(k.clone()).map_err(|e| e.to_string())?,
                    None => LineKind::default(),
                };
                let str_of = |key: &str| {
                    args.get(key)
                        .and_then(|v| v.as_str())
                        .unwrap_or_default()
                        .to_string()
                };
                let line = SpokenLine {
                    speaker: entity("speaker"),
                    speaker_name: str_of("name"),
                    line_id: str_of("line_id"),
                    text: text.to_string(),
                    kind,
                    to: entity("to"),
                    mood: str_of("mood"),
                    secs: args.get("secs").and_then(|v| v.as_f64()).unwrap_or(0.0) as f32,
                    run: args.get("run").and_then(|v| v.as_u64()).unwrap_or(0),
                };
                let secs = line.duration();
                world.write_message(line);
                Ok(json!({ "secs": secs }))
            },
        )
        .register_api(
            "speech.subtitles",
            "The lines the listener hears now (what Audio wrote into Subtitles).",
            "{}",
            |world, _| {
                serde_json::to_value(world.resource::<Subtitles>()).map_err(|e| e.to_string())
            },
        );
}
