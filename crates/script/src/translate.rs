//! The game's words in other languages (scripting-research.md §40): a table a language,
//! `strings/<lang>.csv` under the scripts folder, translating every line, option, topic,
//! speaker's name and quest text by its id, read as the game shows them.
//!
//! * **Ids.** A line's id is its `#line:` tag ([`crate::lines`]), unique in the project and
//!   never changed once written, so a translation stays with its line through rewrites and
//!   moves. A line without one is keyed by where it is (`<file>:<node>:L<line>`); a topic by
//!   its node (`<file>:<node>:topic`), a speaker's name as `name:<name>`, quest texts by
//!   their quest and field (`quest:<id>:title`, `quest:<id>:<stage>:log`, an objective by its
//!   place in its stage, `quest:<id>:<stage>:<n>`).
//! * **The table** (Yarn Spinner's strings file, gettext's previous-msgid): a row an id, with
//!   the translation (`text`), the text it translates (`source`) and that text's `lock` (a
//!   hash). [`merge`] writes it for a language: new lines added untranslated (`new`), lines
//!   gone taken out, and a line whose text changed since it was translated marked `stale`,
//!   with what it said then (`was`), until the translator has looked at it again and cleared
//!   the mark. A `stand_in` translation is a placeholder, not a translator's.
//! * **At run time** ([`Words`]): the language's table, then its parent's (`pt-BR`, then
//!   `pt`), then the text as written. A stale translation is still shown when its line is
//!   keyed by its own id (it translates an earlier wording of the same line), not when it is
//!   keyed by its place, which may hold another line now. Values in a line (`{$name}`) go
//!   into the translation by their expression, wherever the translator moved them; Yarn's
//!   `[plural]`, `[ordinal]` and `[select]` markup picks its words by the language's rules
//!   (CLDR's plural categories).
//! * **The pseudo-language** (`qps`, Windows' and Unity's pseudo-localisation): every text as
//!   written with its letters accented, longer (by Unity's default expansion table) and in
//!   brackets, so text the tables never reach and text too long for its box show at once.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::SystemTime;

use bevy_ecs::prelude::*;
use serde::Serialize;
use serde_json::{Value as Json, json};

use crate::lines::{field, lock_of, parse_csv, rows_of};
use crate::story::{DIALOGUE_FOLDER, QuestBook, QuestDef, compile_yarn, find_files};

/// The folder the tables are in, under the scripts folder.
pub const STRINGS_FOLDER: &str = "strings";
/// The language the `.yarn` and `.quest` files are written in, unless set otherwise.
pub const WRITTEN: &str = "en";
/// The pseudo-language's code (Windows' `qps-ploc`).
pub const PSEUDO: &str = "qps";
/// A table's columns, in order.
pub const COLUMNS: [&str; 14] = [
    "language", "id", "text", "status", "source", "was", "kind", "speaker", "mood", "file", "node",
    "line", "lock", "comment",
];
/// A row's statuses: translated (""), not yet (`new`), its line changed since (`stale`), a
/// placeholder translation (`stand_in`).
pub const STATUSES: [&str; 4] = ["", "new", "stale", "stand_in"];

// ------------------------------------------------------------------------------ sources

/// Something the game shows that a table translates: a line, an option, a line group's item,
/// a topic, a speaker's name, a quest's text.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Source {
    pub id: String,
    pub text: String,
    /// line, option, group, topic, name, quest, log, objective or ui.
    pub kind: String,
    pub speaker: String,
    pub mood: String,
    pub file: String,
    pub node: String,
    pub line: u32,
    /// For the translator: the writer's `//` note, and what in it the game fills in.
    pub note: String,
}

/// A line's id in the tables: its `#line:` tag, else where it is.
pub fn row_id(path: &str, node: &str, line: u32, id: &str) -> String {
    if id.is_empty() {
        format!("{path}:{node}:L{line}")
    } else {
        id.to_string()
    }
}

/// Whether an id says where its text is rather than which text it is (a line without a
/// `#line:` tag, a quest's objective by its place): another text may be there now.
pub fn positional(id: &str) -> bool {
    let last = id.rsplit(':').next().unwrap_or("");
    let digits = |s: &str| !s.is_empty() && s.chars().all(|c| c.is_ascii_digit());
    (id.contains(':') && last.strip_prefix('L').is_some_and(digits))
        || (id.starts_with("quest:") && digits(last))
}

/// What the game fills in in a text, for the translator's note.
fn fills_note(text: &str, note: &str) -> String {
    let vals: Vec<String> = exprs(text).iter().map(|v| format!("{{{v}}}")).collect();
    let mut out = note.to_string();
    if !vals.is_empty() {
        if !out.is_empty() {
            out.push_str(" · ");
        }
        out.push_str(&format!(
            "keep {} as written (the game fills {} in)",
            vals.join(", "),
            if vals.len() == 1 { "it" } else { "them" }
        ));
    }
    out
}

/// Everything the tables translate, in the order a table lists it: each `.yarn` file's
/// lines, options, line-group items and topics; the speakers' names; then each quest's
/// texts.
pub fn sources(root: &Path) -> Vec<Source> {
    let mut out = Vec::new();
    let mut names = BTreeSet::new();
    for f in find_files(root, DIALOGUE_FOLDER, "yarn") {
        let Ok(text) = crate::mods::read(root, &f) else {
            continue;
        };
        let c = compile_yarn(&text, &f);
        for r in rows_of(&f, &c) {
            if r.text.trim().is_empty() {
                continue;
            }
            if r.kind != "option" && !matches!(r.speaker.as_str(), "" | "_" | "player") {
                names.insert(r.speaker.clone());
            }
            out.push(Source {
                id: row_id(&r.file, &r.node, r.line, &r.id),
                note: fills_note(&r.text, &r.note),
                text: r.text,
                kind: r.kind,
                speaker: r.speaker,
                mood: r.mood,
                file: r.file,
                node: r.node,
                line: r.line,
            });
        }
        for n in &c.nodes {
            if let Some(t) = n.topic.as_ref().filter(|t| !t.trim().is_empty()) {
                out.push(Source {
                    id: format!("{f}:{}:topic", n.title),
                    text: t.clone(),
                    kind: "topic".into(),
                    speaker: "player".into(),
                    file: f.clone(),
                    node: n.title.clone(),
                    line: n.line,
                    note: "a topic in the list of things to ask about".into(),
                    ..Default::default()
                });
            }
        }
    }
    for name in names {
        out.push(Source {
            id: format!("name:{name}"),
            text: name,
            kind: "name".into(),
            note: "a speaker's name, as the conversation screen and the subtitles show it".into(),
            ..Default::default()
        });
    }
    out.push(Source {
        id: "story:goodbye".into(),
        text: "Goodbye.".into(),
        kind: "ui".into(),
        speaker: "player".into(),
        note: "ends a conversation (the last of the topics)".into(),
        ..Default::default()
    });
    let mut book = QuestBook::default();
    book.reload(root);
    for d in &book.defs {
        quest_sources(d, &mut out);
    }
    out
}

/// A quest's texts: its name, summary, giver, region, and each stage's log and objectives.
pub fn quest_sources(d: &QuestDef, out: &mut Vec<Source>) {
    let file = format!("quests/{}", d.id);
    let mut put = |id: String, text: &str, kind: &str, node: &str, note: &str| {
        if !text.trim().is_empty() {
            let roles = roles_of(text);
            let mut note = note.to_string();
            if !roles.is_empty() {
                note.push_str(&format!(
                    " · keep {} as written (who or what the quest found for it)",
                    roles.join(", ")
                ));
            }
            out.push(Source {
                id,
                text: text.to_string(),
                kind: kind.into(),
                file: file.clone(),
                node: node.into(),
                note,
                ..Default::default()
            });
        }
    };
    let q = &d.id;
    put(
        format!("quest:{q}:title"),
        &d.title,
        "quest",
        "",
        "the quest's name",
    );
    put(
        format!("quest:{q}:summary"),
        &d.summary,
        "quest",
        "",
        "the journal's summary",
    );
    put(
        format!("quest:{q}:giver"),
        &d.giver,
        "quest",
        "",
        "who gives it",
    );
    put(
        format!("quest:{q}:giver_title"),
        &d.giver_title,
        "quest",
        "",
        "the giver's title",
    );
    put(
        format!("quest:{q}:region"),
        &d.region,
        "quest",
        "",
        "where it is",
    );
    for s in d.stage_list() {
        put(
            format!("quest:{q}:{}:log", s.id),
            &s.log,
            "log",
            &s.id,
            "the journal's entry from this stage on",
        );
        for (j, o) in s.objectives.iter().enumerate() {
            put(
                format!("quest:{q}:{}:{j}", s.id),
                &o.text,
                "objective",
                &s.id,
                "an objective, in the journal and on the screen",
            );
        }
    }
}

/// `{role}`s in a quest's text.
fn roles_of(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut rest = text;
    while let Some(i) = rest.find('{') {
        let Some(j) = rest[i..].find('}') else {
            break;
        };
        out.push(rest[i..i + j + 1].to_string());
        rest = &rest[i + j + 1..];
    }
    out
}

// -------------------------------------------------------------------------------- table

/// A row of a language's table.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Row {
    pub language: String,
    pub id: String,
    /// The translation ("" while there is none).
    pub text: String,
    /// "" (translated), `new`, `stale` or `stand_in`.
    pub status: String,
    /// The text it translates, as written now.
    pub source: String,
    /// For a stale row: what the line said when it was translated.
    pub was: String,
    pub kind: String,
    pub speaker: String,
    pub mood: String,
    pub file: String,
    pub node: String,
    pub line: u32,
    /// The lock of the text it was translated from (a changed text has another).
    pub lock: String,
    pub comment: String,
}

/// Reads a table (CSV with a header row; only `id` and `text` are needed, so a translator's
/// own sheet of two columns does).
pub fn read_table(text: &str) -> Result<Vec<Row>, String> {
    let cells = parse_csv(text.trim_start_matches('\u{feff}'));
    let Some(head) = cells.first() else {
        return Ok(Vec::new());
    };
    let col = |name: &str| {
        head.iter()
            .position(|h| h.trim().eq_ignore_ascii_case(name))
    };
    let id_at = col("id").ok_or("the table has no id column")?;
    let text_at = col("text").ok_or("the table has no text column")?;
    let at: Vec<Option<usize>> = COLUMNS.iter().map(|c| col(c)).collect();
    let get = |r: &Vec<String>, k: usize| at[k].and_then(|i| r.get(i)).cloned().unwrap_or_default();
    let mut out = Vec::new();
    for r in &cells[1..] {
        let id = r
            .get(id_at)
            .map(|s| s.trim().to_string())
            .unwrap_or_default();
        if id.is_empty() {
            continue;
        }
        out.push(Row {
            language: get(r, 0),
            id,
            text: r.get(text_at).cloned().unwrap_or_default(),
            status: get(r, 3).trim().to_string(),
            source: get(r, 4),
            was: get(r, 5),
            kind: get(r, 6),
            speaker: get(r, 7),
            mood: get(r, 8),
            file: get(r, 9),
            node: get(r, 10),
            line: get(r, 11).trim().parse().unwrap_or(0),
            lock: get(r, 12).trim().to_string(),
            comment: get(r, 13),
        });
    }
    Ok(out)
}

/// A table as CSV (RFC 4180, a header row first).
pub fn table_csv(rows: &[Row]) -> String {
    let mut out = COLUMNS.join(",");
    out.push('\n');
    for r in rows {
        let line = if r.line > 0 {
            r.line.to_string()
        } else {
            String::new()
        };
        let cells = [
            &r.language,
            &r.id,
            &r.text,
            &r.status,
            &r.source,
            &r.was,
            &r.kind,
            &r.speaker,
            &r.mood,
            &r.file,
            &r.node,
            &line,
            &r.lock,
            &r.comment,
        ];
        let cells: Vec<String> = cells.iter().map(|c| field(c)).collect();
        out.push_str(&cells.join(","));
        out.push('\n');
    }
    out
}

/// Whether a row's translation is of an earlier wording of `src`.
fn is_stale(r: &Row, src: &str) -> bool {
    r.status == "stale"
        || if r.lock.is_empty() {
            !r.source.is_empty() && r.source != src
        } else {
            r.lock != lock_of(src)
        }
}

/// What [`merge`] did.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Merged {
    /// Lines new since (untranslated).
    pub added: Vec<String>,
    /// Rows taken out: their lines are gone.
    pub removed: Vec<String>,
    /// Translations marked stale now: their lines changed since.
    pub stale: Vec<String>,
}

/// The table for `lang` as it should be now: a row for every source, in order, keeping
/// every translation of `old`; lines changed since their translation marked stale (with
/// what they said then), new ones added untranslated, gone ones taken out.
pub fn merge(lang: &str, sources: &[Source], old: &[Row]) -> (Vec<Row>, Merged) {
    let by_id: HashMap<&str, &Row> = old.iter().map(|r| (r.id.as_str(), r)).collect();
    let mut out = Vec::with_capacity(sources.len());
    let mut did = Merged::default();
    let mut seen = BTreeSet::new();
    for s in sources {
        if !seen.insert(s.id.as_str()) {
            continue;
        }
        let lock = lock_of(&s.text);
        let mut r = Row {
            language: lang.to_string(),
            id: s.id.clone(),
            source: s.text.clone(),
            kind: s.kind.clone(),
            speaker: s.speaker.clone(),
            mood: s.mood.clone(),
            file: s.file.clone(),
            node: s.node.clone(),
            line: s.line,
            lock: lock.clone(),
            comment: s.note.clone(),
            ..Default::default()
        };
        match by_id.get(s.id.as_str()) {
            None => {
                r.status = "new".into();
                did.added.push(s.id.clone());
            }
            Some(o) if o.text.trim().is_empty() => r.status = "new".into(),
            Some(o) => {
                r.text = o.text.clone();
                r.was = o.was.clone();
                let changed = if o.lock.is_empty() {
                    !o.source.is_empty() && o.source != s.text
                } else {
                    o.lock != lock
                };
                r.status = if changed {
                    if r.was.is_empty() {
                        r.was = o.source.clone();
                    }
                    did.stale.push(s.id.clone());
                    "stale".into()
                } else if o.status == "new" {
                    // Translated in the sheet since, its mark left.
                    String::new()
                } else {
                    o.status.clone()
                };
                if r.status != "stale" {
                    r.was.clear();
                }
            }
        }
        out.push(r);
    }
    for o in old {
        if !seen.contains(o.id.as_str()) {
            did.removed.push(o.id.clone());
        }
    }
    (out, did)
}

/// How far a language's table is.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Coverage {
    pub lang: String,
    /// Texts to translate, and how many are translated (by a translator), translated by a
    /// stand-in, stale, missing (no translation).
    pub count: usize,
    pub translated: usize,
    pub stand_in: usize,
    pub stale: usize,
    pub missing: usize,
    /// Rows whose lines are gone.
    pub gone: usize,
    /// What is wrong with translations: (id, message).
    pub problems: Vec<(String, String)>,
}

/// A source and its translation, as the editor lists them.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Entry {
    pub source: Source,
    pub text: String,
    /// translated, stand_in, stale or missing.
    pub state: String,
    pub was: String,
}

/// What a table says of each source, and how far it is.
pub fn coverage(lang: &str, sources: &[Source], rows: &[Row]) -> (Coverage, Vec<Entry>) {
    let by_id: HashMap<&str, &Row> = rows.iter().map(|r| (r.id.as_str(), r)).collect();
    let mut c = Coverage {
        lang: lang.to_string(),
        count: sources.len(),
        ..Default::default()
    };
    let mut entries = Vec::with_capacity(sources.len());
    let ids: BTreeSet<&str> = sources.iter().map(|s| s.id.as_str()).collect();
    let mut seen_rows = BTreeSet::new();
    for r in rows {
        if !seen_rows.insert(r.id.as_str()) {
            c.problems.push((
                r.id.clone(),
                "the table has this id twice; the last one is used".into(),
            ));
        }
    }
    c.gone = rows.iter().filter(|r| !ids.contains(r.id.as_str())).count();
    for s in sources {
        let row = by_id
            .get(s.id.as_str())
            .filter(|r| !r.text.trim().is_empty());
        let state = match row {
            None => {
                c.missing += 1;
                "missing"
            }
            Some(r) if is_stale(r, &s.text) => {
                c.stale += 1;
                "stale"
            }
            Some(r) if r.status == "stand_in" => {
                c.stand_in += 1;
                "stand_in"
            }
            Some(_) => {
                c.translated += 1;
                "translated"
            }
        };
        if let Some(r) = row {
            for p in check(&s.text, &r.text) {
                c.problems.push((s.id.clone(), p));
            }
        }
        entries.push(Entry {
            source: s.clone(),
            text: row.map(|r| r.text.clone()).unwrap_or_default(),
            state: state.into(),
            was: row.map(|r| r.was.clone()).unwrap_or_default(),
        });
    }
    (c, entries)
}

/// What is wrong with a translation of `src`: a value the line doesn't have, one it leaves
/// out, markup not closed.
pub fn check(src: &str, text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let want = exprs(src);
    let have = exprs(text);
    for h in &have {
        let numbered = h.chars().all(|c| c.is_ascii_digit())
            && h.parse::<usize>().is_ok_and(|i| i < want.len());
        if !want.contains(h) && !numbered {
            out.push(format!(
                "{{{h}}} isn't in the line as written: the game can't fill it in"
            ));
        }
    }
    let mut told = BTreeSet::new();
    for (i, w) in want.iter().enumerate() {
        if !have.contains(w) && !have.contains(&i.to_string()) && told.insert(w.as_str()) {
            out.push(format!(
                "the translation leaves out {{{w}}}, which the game fills in"
            ));
        }
    }
    for kind in MARKUP {
        let open = text.matches(&format!("[{kind} ")).count();
        if open > 0 && text.matches("/]").count() < open {
            out.push(format!("a [{kind} …] isn't closed with /]"));
        }
    }
    out
}

/// A language's table file.
pub fn table_path(root: &Path, lang: &str) -> PathBuf {
    root.join(STRINGS_FOLDER).join(format!("{lang}.csv"))
}

/// The languages with a table, in order.
pub fn languages(root: &Path) -> Vec<String> {
    let mut out: Vec<String> = find_files(root, STRINGS_FOLDER, "csv")
        .iter()
        .filter_map(|f| {
            let name = f.rsplit('/').next()?;
            Some(name.strip_suffix(".csv")?.to_string())
        })
        .collect();
    out.sort();
    out.dedup();
    out
}

/// Reads `lang`'s table (none: empty), the mods' rows merged in by line id
/// ([`crate::mods`]).
pub fn load_rows(root: &Path, lang: &str) -> Result<Vec<Row>, String> {
    let rel = format!("{STRINGS_FOLDER}/{lang}.csv");
    match crate::mods::read(root, &rel) {
        Ok(t) => read_table(&t).map_err(|e| format!("{rel}: {e}")),
        Err(_) => Ok(Vec::new()),
    }
}

/// The game's own table for `lang`, without the mods' rows (what [`write_table`] rewrites).
fn own_rows(root: &Path, lang: &str) -> Result<Vec<Row>, String> {
    match std::fs::read_to_string(table_path(root, lang)) {
        Ok(t) => read_table(&t).map_err(|e| format!("{STRINGS_FOLDER}/{lang}.csv: {e}")),
        Err(_) => Ok(Vec::new()),
    }
}

/// Writes `lang`'s table as it should be now ([`merge`]).
pub fn write_table(root: &Path, lang: &str) -> Result<(Merged, Coverage), String> {
    check_code(lang)?;
    let src = sources(root);
    let old = own_rows(root, lang)?;
    let (rows, did) = merge(lang, &src, &old);
    let path = table_path(root, lang);
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    }
    std::fs::write(&path, table_csv(&rows)).map_err(|e| format!("{}: {e}", path.display()))?;
    let (cov, _) = coverage(lang, &src, &rows);
    Ok((did, cov))
}

/// A language code as the tables are named (`pt-BR`, `de`): letters, digits and `-`.
pub fn check_code(lang: &str) -> Result<(), String> {
    let ok = !lang.is_empty()
        && lang.len() <= 20
        && lang.chars().all(|c| c.is_ascii_alphanumeric() || c == '-');
    if ok {
        Ok(())
    } else {
        Err(format!(
            "'{lang}' isn't a language code (like de, pt-BR or zh-Hans)"
        ))
    }
}

/// `pt-BR` → `pt-BR`, `pt`: the language, then the ones it falls back on (Unreal's culture
/// fallback).
pub fn chain(lang: &str) -> Vec<String> {
    let lang = lang.replace('_', "-");
    let mut out = vec![lang.clone()];
    let mut cur = lang.as_str();
    while let Some(i) = cur.rfind('-') {
        cur = &cur[..i];
        out.push(cur.to_string());
    }
    out
}

fn primary(lang: &str) -> String {
    lang.split(['-', '_'])
        .next()
        .unwrap_or("")
        .to_ascii_lowercase()
}

// ------------------------------------------------------------------------------ at run time

/// A language's table as the game reads it.
#[derive(Debug, Default)]
pub struct Table {
    pub lang: String,
    pub rows: HashMap<String, Row>,
}

/// What the game looks texts up in: the language shown, its tables, most specific first.
#[derive(Clone, Debug, Default)]
pub struct Words {
    /// The language shown ("" or the written one: as written).
    pub lang: String,
    pub written: String,
    pub pseudo: bool,
    /// Stale translations are shown (of lines keyed by their own ids).
    pub stale: bool,
    pub tables: Vec<Arc<Table>>,
    /// Goes up whenever any of this changes.
    pub version: u64,
}

/// Where a shown text came from.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Found {
    /// The language shown is the one written.
    #[default]
    Written,
    Translated,
    StandIn,
    /// A translation of an earlier wording.
    Stale,
    /// No translation: as written.
    Missing,
    Pseudo,
}

/// A text as it is to be shown (its values not filled in yet), where it came from and the
/// language it is in.
#[derive(Clone, Debug)]
pub struct Said {
    pub text: String,
    pub found: Found,
    pub lang: String,
}

impl Words {
    fn written(&self) -> &str {
        if self.written.is_empty() {
            WRITTEN
        } else {
            &self.written
        }
    }

    /// Shows texts as written.
    pub fn as_written(&self) -> bool {
        !self.pseudo && (self.lang.is_empty() || self.lang == self.written())
    }

    /// `src` (the text as written, id `id`) in the language shown.
    pub fn find(&self, id: &str, src: &str) -> Said {
        let written = self.written().to_string();
        if self.pseudo {
            return Said {
                text: pseudo(src),
                found: Found::Pseudo,
                lang: written,
            };
        }
        if self.as_written() {
            return Said {
                text: src.to_string(),
                found: Found::Written,
                lang: written,
            };
        }
        for t in &self.tables {
            let Some(r) = t.rows.get(id).filter(|r| !r.text.trim().is_empty()) else {
                continue;
            };
            let stale = is_stale(r, src);
            if stale && (!self.stale || positional(id)) {
                continue;
            }
            return Said {
                text: r.text.clone(),
                found: if stale {
                    Found::Stale
                } else if r.status == "stand_in" {
                    Found::StandIn
                } else {
                    Found::Translated
                },
                lang: t.lang.clone(),
            };
        }
        Said {
            text: src.to_string(),
            found: Found::Missing,
            lang: written,
        }
    }

    /// A text without values (a quest's) in the language shown.
    pub fn text(&self, id: &str, src: &str) -> String {
        if self.as_written() {
            return src.to_string();
        }
        self.find(id, src).text
    }
}

/// The game's language: what it shows, and what it looked up since it was set.
#[derive(Resource, Debug)]
pub struct Language {
    /// The language shown: a table's code, `qps` (the pseudo-language), or "" (as written).
    pub lang: String,
    /// The language the files are written in.
    pub written: String,
    /// Stale translations are shown.
    pub stale: bool,
    pub words: Words,
    pub tally: Tally,
    stamps: Vec<(PathBuf, Option<(SystemTime, u64)>)>,
    loaded: Option<(String, PathBuf, bool, String)>,
    checked: f64,
    /// Looked at again on the next step.
    pub(crate) poke: bool,
}

impl Default for Language {
    fn default() -> Self {
        Self {
            lang: String::new(),
            written: WRITTEN.into(),
            stale: true,
            words: Words::default(),
            tally: Tally::default(),
            stamps: Vec::new(),
            loaded: None,
            checked: f64::NEG_INFINITY,
            poke: true,
        }
    }
}

/// What the game looked up since the language was set.
#[derive(Clone, Debug, Default, Serialize)]
pub struct Tally {
    pub written: usize,
    pub translated: usize,
    pub stand_in: usize,
    pub stale: usize,
    pub missing: usize,
    pub pseudo: usize,
    /// The last texts shown untranslated: (id, text as written).
    pub missed: Vec<(String, String)>,
}

impl Tally {
    fn count(&mut self, id: &str, src: &str, f: Found) {
        match f {
            Found::Written => self.written += 1,
            Found::Translated => self.translated += 1,
            Found::StandIn => self.stand_in += 1,
            Found::Stale => self.stale += 1,
            Found::Pseudo => self.pseudo += 1,
            Found::Missing => {
                self.missing += 1;
                if !self.missed.iter().any(|(i, _)| i == id) {
                    self.missed.push((id.to_string(), src.to_string()));
                    if self.missed.len() > 24 {
                        self.missed.remove(0);
                    }
                }
            }
        }
    }
}

impl Language {
    /// Reads the tables again if the language or a table changed: whether anything did.
    pub fn refresh(&mut self, root: &Path) -> bool {
        let lang = self.lang.trim().replace('_', "-");
        let pseudo = lang.eq_ignore_ascii_case(PSEUDO) || lang.eq_ignore_ascii_case("pseudo");
        let codes = if pseudo || lang.is_empty() || lang == self.written {
            Vec::new()
        } else {
            chain(&lang)
        };
        let stamps: Vec<_> = codes
            .iter()
            .map(|c| {
                let p = table_path(root, c);
                let s = crate::mods::stamp(root, &format!("{STRINGS_FOLDER}/{c}.csv"));
                (p, s)
            })
            .collect();
        let key = (
            lang.clone(),
            root.to_path_buf(),
            self.stale,
            self.written.clone(),
        );
        if self.loaded.as_ref() == Some(&key) && stamps == self.stamps {
            return false;
        }
        let mut tables = Vec::new();
        for c in &codes {
            match load_rows(root, c) {
                Ok(rows) if !rows.is_empty() => tables.push(Arc::new(Table {
                    lang: c.clone(),
                    rows: rows.into_iter().map(|r| (r.id.clone(), r)).collect(),
                })),
                Ok(_) => {}
                Err(e) => engine_core::log::warn!("language: {e}"),
            }
        }
        self.stamps = stamps;
        self.loaded = Some(key);
        self.words = Words {
            lang: if pseudo { PSEUDO.into() } else { lang },
            written: self.written.clone(),
            pseudo,
            stale: self.stale,
            tables,
            version: self.words.version + 1,
        };
        true
    }
}

/// Keeps the language's tables fresh (they are read again when a file changes) and the
/// quests' journal texts in it (every half second, or at once after a change).
pub(crate) fn step(world: &mut World, now: f64) {
    let root = crate::scripts_root(world);
    let Some(mut lang) = world.get_resource_mut::<Language>() else {
        return;
    };
    if !lang.poke && now - lang.checked < 0.5 {
        return;
    }
    lang.poke = false;
    lang.checked = now;
    lang.refresh(&root);
    let words = lang.words.clone();
    if let Some(mut book) = world.get_resource_mut::<QuestBook>()
        && book.words.version != words.version
    {
        book.words = words;
        book.resend();
    }
}

/// A text of a conversation as it is shown: in the language shown, its values (`vals`, the
/// text's `{expressions}` in order, each already a string) filled in, its markup done.
pub fn say(world: &mut World, id: &str, src: &str, vals: &[String]) -> String {
    // The planner reads its ways as written.
    if world.contains_resource::<crate::quest_play::Planning>() {
        return render(src, src, vals, WRITTEN, true);
    }
    let Some(mut lang) = world.get_resource_mut::<Language>() else {
        return render(src, src, vals, WRITTEN, true);
    };
    let said = lang.words.find(id, src);
    lang.tally.count(id, src, said.found);
    let in_order = matches!(said.found, Found::Written | Found::Missing | Found::Pseudo);
    render(&said.text, src, vals, &said.lang, in_order)
}

/// A name as the game shows it (`name:<name>`), as written when not translated.
pub fn name(world: &World, name: &str) -> String {
    match world.get_resource::<Language>() {
        Some(l) if !name.is_empty() && !l.words.as_written() => {
            l.words.text(&format!("name:{name}"), name)
        }
        _ => name.to_string(),
    }
}

// ---------------------------------------------------------------------- values and markup

/// Yarn Spinner's replacement markup.
const MARKUP: [&str; 3] = ["plural", "ordinal", "select"];

/// A text's `{expressions}`, in order (as written between the braces, trimmed), skipping
/// `\{`.
pub fn exprs(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        match c {
            '\\' => {
                chars.next();
            }
            '{' => {
                let mut inner = String::new();
                let mut closed = false;
                for c in chars.by_ref() {
                    if c == '}' {
                        closed = true;
                        break;
                    }
                    inner.push(c);
                }
                if closed {
                    out.push(inner.trim().to_string());
                }
            }
            _ => {}
        }
    }
    out
}

/// `text` (`src` translated, or `src` itself) as shown: each `{expression}` replaced by its
/// value (`vals` are `src`'s expressions' values, in order: `in_order` takes them so, else
/// each is found by its expression, or `{0}` by number), `\x` as `x`, and Yarn's `[plural]`,
/// `[ordinal]` and `[select]` markup done by `lang`'s rules.
pub fn render(text: &str, src: &str, vals: &[String], lang: &str, in_order: bool) -> String {
    let names = exprs(src);
    let k = std::cell::Cell::new(0usize);
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len() + 16);
    let mut i = 0;
    let mut value = |inner: &str| -> Option<String> {
        let key = inner.trim();
        let at = if in_order {
            k.set(k.get() + 1);
            Some(k.get() - 1)
        } else {
            names.iter().position(|n| n == key).or_else(|| {
                key.parse::<usize>()
                    .ok()
                    .filter(|_| key.chars().all(|c| c.is_ascii_digit()))
            })
        };
        at.and_then(|i| vals.get(i)).cloned()
    };
    while i < chars.len() {
        match chars[i] {
            '\\' => {
                if let Some(c) = chars.get(i + 1) {
                    out.push(*c);
                }
                i += 2;
            }
            '{' => match chars[i + 1..].iter().position(|c| *c == '}') {
                Some(j) => {
                    let inner: String = chars[i + 1..i + 1 + j].iter().collect();
                    match value(&inner) {
                        Some(v) => out.push_str(&v),
                        None => {
                            out.push('{');
                            out.push_str(&inner);
                            out.push('}');
                        }
                    }
                    i += j + 2;
                }
                None => {
                    out.extend(&chars[i..]);
                    break;
                }
            },
            '[' => {
                let before = k.get();
                match markup(&chars, i, &mut value, lang) {
                    Some((said, end)) => {
                        out.push_str(&said);
                        i = end;
                    }
                    None => {
                        // Not markup after all: its values are read again as text.
                        k.set(before);
                        out.push('[');
                        i += 1;
                    }
                }
            }
            c => {
                out.push(c);
                i += 1;
            }
        }
    }
    out
}

/// `[plural value={$n} one="a pie" other="% pies" /]` at `chars[at]`: what it says (with `%`
/// as the value) and where it ends; None when it isn't such markup.
fn markup(
    chars: &[char],
    at: usize,
    value: &mut dyn FnMut(&str) -> Option<String>,
    lang: &str,
) -> Option<(String, usize)> {
    let mut i = at + 1;
    let word = |i: &mut usize| {
        let s = *i;
        while *i < chars.len() && (chars[*i].is_alphanumeric() || chars[*i] == '_') {
            *i += 1;
        }
        chars[s..*i].iter().collect::<String>()
    };
    let kind = word(&mut i);
    if !MARKUP.contains(&kind.as_str()) || !chars.get(i).is_some_and(|c| c.is_whitespace()) {
        return None;
    }
    let mut attrs: Vec<(String, String)> = Vec::new();
    loop {
        while chars.get(i).is_some_and(|c| c.is_whitespace()) {
            i += 1;
        }
        match chars.get(i) {
            None => return None,
            Some('/') if chars.get(i + 1) == Some(&']') => {
                i += 2;
                break;
            }
            Some(']') => {
                i += 1;
                break;
            }
            _ => {}
        }
        let name = word(&mut i);
        if name.is_empty() || chars.get(i) != Some(&'=') {
            return None;
        }
        i += 1;
        let v = match chars.get(i) {
            Some('"') => {
                i += 1;
                let mut s = String::new();
                loop {
                    match chars.get(i) {
                        None => return None,
                        Some('"') => {
                            i += 1;
                            break;
                        }
                        Some('\\') => {
                            s.push('\\');
                            if let Some(c) = chars.get(i + 1) {
                                s.push(*c);
                            }
                            i += 2;
                        }
                        Some('{') => {
                            let j = chars[i + 1..].iter().position(|c| *c == '}')?;
                            let inner: String = chars[i + 1..i + 1 + j].iter().collect();
                            s.push_str(&value(&inner).unwrap_or_else(|| format!("{{{inner}}}")));
                            i += j + 2;
                        }
                        Some(c) => {
                            s.push(*c);
                            i += 1;
                        }
                    }
                }
                s
            }
            Some('{') => {
                let j = chars[i + 1..].iter().position(|c| *c == '}')?;
                let inner: String = chars[i + 1..i + 1 + j].iter().collect();
                i += j + 2;
                value(&inner).unwrap_or_default()
            }
            _ => {
                let s = i;
                while chars
                    .get(i)
                    .is_some_and(|c| !c.is_whitespace() && *c != '/' && *c != ']')
                {
                    i += 1;
                }
                chars[s..i].iter().collect()
            }
        };
        attrs.push((name, v));
    }
    let v = attrs
        .iter()
        .find(|(k, _)| k == "value")
        .map(|(_, v)| v.clone())
        .unwrap_or_default();
    let pick = match kind.as_str() {
        "select" => v.clone(),
        _ => {
            let n: f64 = v.trim().parse().unwrap_or(f64::NAN);
            if n.is_nan() {
                "other".into()
            } else if kind == "plural" {
                plural(lang, n).into()
            } else {
                ordinal(lang, n).into()
            }
        }
    };
    let said = attrs
        .iter()
        .find(|(k, _)| *k == pick)
        .or_else(|| attrs.iter().find(|(k, _)| k == "other"))
        .map(|(_, s)| s.clone())
        .unwrap_or_default();
    // `%` is the value; `\%` a percent sign.
    let mut out = String::new();
    let mut it = said.chars();
    while let Some(c) = it.next() {
        match c {
            '\\' => {
                if let Some(n) = it.next() {
                    out.push(n);
                }
            }
            '%' => out.push_str(&v),
            c => out.push(c),
        }
    }
    Some((out, i))
}

/// The plural category of `n` in `lang` (CLDR's cardinal rules, for the languages games are
/// most often translated into): zero, one, two, few, many or other.
pub fn plural(lang: &str, n: f64) -> &'static str {
    let whole = n.fract() == 0.0;
    let i = n.abs().trunc() as u64;
    let lang_l = lang.to_ascii_lowercase();
    match primary(lang).as_str() {
        "ja" | "zh" | "ko" | "vi" | "th" | "id" | "ms" | "lo" | "my" | "km" => "other",
        "pt" if !lang_l.starts_with("pt-pt") => {
            if i <= 1 {
                "one"
            } else {
                "other"
            }
        }
        "fr" => {
            if i <= 1 {
                "one"
            } else {
                "other"
            }
        }
        "pl" => {
            if !whole {
                "other"
            } else if i == 1 {
                "one"
            } else if (2..=4).contains(&(i % 10)) && !(12..=14).contains(&(i % 100)) {
                "few"
            } else {
                "many"
            }
        }
        "ru" | "uk" | "be" => {
            if !whole {
                "other"
            } else if i % 10 == 1 && i % 100 != 11 {
                "one"
            } else if (2..=4).contains(&(i % 10)) && !(12..=14).contains(&(i % 100)) {
                "few"
            } else {
                "many"
            }
        }
        "cs" | "sk" => {
            if !whole {
                "many"
            } else if i == 1 {
                "one"
            } else if (2..=4).contains(&i) {
                "few"
            } else {
                "other"
            }
        }
        "ar" => {
            if !whole {
                "other"
            } else {
                match i {
                    0 => "zero",
                    1 => "one",
                    2 => "two",
                    _ if (3..=10).contains(&(i % 100)) => "few",
                    _ if (11..=99).contains(&(i % 100)) => "many",
                    _ => "other",
                }
            }
        }
        "he" => match (whole, i) {
            (true, 1) => "one",
            (true, 2) => "two",
            _ => "other",
        },
        // English, German, Dutch, the Nordic languages, Spanish, Italian, Finnish and most
        // others: one for exactly 1.
        _ => {
            if whole && i == 1 {
                "one"
            } else {
                "other"
            }
        }
    }
}

/// The ordinal category of `n` in `lang` (CLDR's ordinal rules: 1st, 2nd, 3rd, 4th).
pub fn ordinal(lang: &str, n: f64) -> &'static str {
    let i = n.abs().trunc() as u64;
    match primary(lang).as_str() {
        "en" => {
            if i % 10 == 1 && i % 100 != 11 {
                "one"
            } else if i % 10 == 2 && i % 100 != 12 {
                "two"
            } else if i % 10 == 3 && i % 100 != 13 {
                "few"
            } else {
                "other"
            }
        }
        "fr" => {
            if i == 1 {
                "one"
            } else {
                "other"
            }
        }
        "sv" => {
            if (i % 10 == 1 || i % 10 == 2) && i % 100 != 11 && i % 100 != 12 {
                "one"
            } else {
                "other"
            }
        }
        "it" => {
            if matches!(i, 8 | 11 | 80 | 800) {
                "many"
            } else {
                "other"
            }
        }
        _ => "other",
    }
}

// --------------------------------------------------------------------------- the pseudo one

fn accent(c: char) -> char {
    match c {
        'a' => 'å',
        'c' => 'ç',
        'd' => 'ď',
        'e' => 'é',
        'g' => 'ĝ',
        'h' => 'ĥ',
        'i' => 'î',
        'j' => 'ĵ',
        'k' => 'ķ',
        'l' => 'ļ',
        'n' => 'ñ',
        'o' => 'ö',
        'r' => 'ŕ',
        's' => 'š',
        't' => 'ţ',
        'u' => 'û',
        'w' => 'ŵ',
        'y' => 'ý',
        'z' => 'ž',
        'A' => 'Å',
        'C' => 'Ç',
        'D' => 'Ď',
        'E' => 'É',
        'G' => 'Ĝ',
        'H' => 'Ĥ',
        'I' => 'Î',
        'J' => 'Ĵ',
        'K' => 'Ķ',
        'L' => 'Ļ',
        'N' => 'Ñ',
        'O' => 'Ö',
        'R' => 'Ŕ',
        'S' => 'Š',
        'T' => 'Ţ',
        'U' => 'Û',
        'W' => 'Ŵ',
        'Y' => 'Ý',
        'Z' => 'Ž',
        c => c,
    }
}

/// How much longer a pseudo text is than its `len` letters: Unity's default expansion table
/// (short texts grow most, as translations of them do).
pub fn expansion(len: usize) -> usize {
    let m = match len {
        0..=10 => 2.0,
        11..=20 => 1.0,
        21..=30 => 0.8,
        31..=50 => 0.6,
        51..=70 => 0.7,
        _ => 0.3,
    };
    (len as f64 * m).ceil() as usize
}

/// `text` in the pseudo-language: its letters accented, longer by [`expansion`] (as words
/// of tildes, so it wraps as words do) and in brackets; its `{values}`, markup and escapes
/// kept as they are (the words in markup's quotes accented).
pub fn pseudo(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len() * 2 + 8);
    let mut seen = 0usize;
    let mut i = 0;
    let mut in_markup = false;
    let mut quoted = false;
    while i < chars.len() {
        let c = chars[i];
        match c {
            '\\' => {
                out.push(c);
                if let Some(n) = chars.get(i + 1) {
                    out.push(*n);
                }
                i += 2;
                seen += 1;
                continue;
            }
            '{' => {
                if let Some(j) = chars[i + 1..].iter().position(|c| *c == '}') {
                    out.extend(&chars[i..i + j + 2]);
                    i += j + 2;
                    seen += 4;
                    continue;
                }
            }
            '[' if !in_markup => {
                let rest: String = chars[i + 1..].iter().take(8).collect();
                if MARKUP.iter().any(|m| rest.starts_with(&format!("{m} "))) {
                    in_markup = true;
                    quoted = false;
                }
            }
            '"' if in_markup => quoted = !quoted,
            ']' if in_markup && !quoted => {
                in_markup = false;
                out.push(c);
                i += 1;
                continue;
            }
            _ => {}
        }
        if in_markup && !quoted {
            out.push(c);
        } else {
            out.push(accent(c));
            seen += 1;
        }
        i += 1;
    }
    let mut pad = expansion(seen);
    let mut tail = String::new();
    while pad > 0 {
        let n = pad.min(5);
        tail.push(' ');
        tail.extend(std::iter::repeat_n('~', n));
        pad -= n;
    }
    format!("[{out}{tail}]")
}

// ------------------------------------------------------------------------------------- APIs

/// Sets the language shown (`lang`: a code, `qps`, or "" for as written), and whether stale
/// translations are shown; the tally starts again.
pub fn set_language(
    world: &mut World,
    lang: Option<&str>,
    stale: Option<bool>,
) -> Result<(), String> {
    if let Some(l) = lang {
        let l = l.trim();
        if !l.is_empty() {
            check_code(l)?;
        }
    }
    {
        let mut res = world.get_resource_or_insert_with(Language::default);
        if let Some(l) = lang {
            res.lang = l.trim().to_string();
        }
        if let Some(s) = stale {
            res.stale = s;
        }
        res.tally = Tally::default();
        res.poke = true;
    }
    let now = world
        .get_resource::<engine_core::prelude::Time>()
        .map(|t| t.elapsed_secs() as f64)
        .unwrap_or(0.0);
    step(world, now);
    Ok(())
}

/// The language now, as `story.language` answers.
pub fn describe(world: &World) -> Json {
    let root = crate::scripts_root(world);
    let mut langs = languages(&root);
    langs.push(PSEUDO.into());
    match world.get_resource::<Language>() {
        Some(l) => json!({
            "lang": if l.words.lang.is_empty() { l.written.clone() } else { l.words.lang.clone() },
            "as_written": l.words.as_written(),
            "written": l.written,
            "pseudo": l.words.pseudo,
            "stale": l.stale,
            "tables": l.words.tables.iter().map(|t| json!({
                "lang": t.lang,
                "rows": t.rows.len(),
            })).collect::<Vec<_>>(),
            "languages": langs,
            "tally": l.tally,
        }),
        None => {
            json!({"lang": WRITTEN, "as_written": true, "written": WRITTEN, "languages": langs})
        }
    }
}

pub(crate) fn register(app: &mut engine_core::App) {
    app.init_resource::<Language>();
    app.register_api(
        "story.language",
        "The language the game shows its lines, options, topics, names and quest texts in: \
         {lang: \"de\"} (its table, strings/de.csv, then as written where it has none), \
         {lang: \"qps\"} (the pseudo-language: accented, longer, in brackets, to find text \
         no table reaches and text too long for its box), {lang: \"\"} (as written); \
         {stale: false} shows a line whose text changed since its translation as written. \
         Returns the language, its tables, the languages there are, and what was shown \
         since it was set (translated, stand-in, stale, missing, and the last missing).",
        r#"{"lang": "de"}"#,
        |world, args| {
            let lang = args.get("lang").and_then(Json::as_str);
            let stale = args.get("stale").and_then(Json::as_bool);
            if let Some(w) = args.get("written").and_then(Json::as_str) {
                check_code(w)?;
                world.get_resource_or_insert_with(Language::default).written = w.to_string();
            }
            if lang.is_some() || stale.is_some() || args.get("written").is_some() {
                set_language(world, lang, stale)?;
            }
            Ok(describe(world))
        },
    );
    app.register_api(
        "story.strings",
        "The translation tables (strings/<lang>.csv): {} lists each language's coverage; \
         {lang: \"de\"} says how far its table is (translated, stand-in, stale: the line \
         changed since, missing) and what is wrong in it (a {value} the line doesn't have \
         or one left out, markup not closed); rows: true lists every text with its \
         translation; write: true writes the table as it should be now (new lines added \
         untranslated, gone ones taken out, changed ones marked stale with what they said \
         when translated), keeping every translation.",
        r#"{"lang": "de", "write": true}"#,
        |world, args| {
            let root = crate::scripts_root(world);
            let Some(lang) = args.get("lang").and_then(Json::as_str) else {
                let src = sources(&root);
                let mut out = Vec::new();
                for l in languages(&root) {
                    let rows = load_rows(&root, &l)?;
                    out.push(
                        serde_json::to_value(coverage(&l, &src, &rows).0)
                            .map_err(|e| e.to_string())?,
                    );
                }
                return Ok(json!({"count": src.len(), "languages": out}));
            };
            check_code(lang)?;
            let mut out = json!({"lang": lang, "path": format!("{STRINGS_FOLDER}/{lang}.csv")});
            if args.get("write").and_then(Json::as_bool) == Some(true) {
                let (did, _) = write_table(&root, lang)?;
                out["written"] = serde_json::to_value(&did).map_err(|e| e.to_string())?;
                if let Some(mut l) = world.get_resource_mut::<Language>() {
                    l.poke = true;
                }
            }
            let src = sources(&root);
            let rows = load_rows(&root, lang)?;
            let (cov, entries) = coverage(lang, &src, &rows);
            out["exists"] = json!(crate::mods::exists(
                &root,
                &format!("{STRINGS_FOLDER}/{lang}.csv")
            ));
            out["coverage"] = serde_json::to_value(&cov).map_err(|e| e.to_string())?;
            if args.get("rows").and_then(Json::as_bool) == Some(true) {
                out["rows"] = serde_json::to_value(&entries).map_err(|e| e.to_string())?;
            }
            Ok(out)
        },
    );
}

/// A coverage line for the console.
pub fn coverage_text(c: &Json) -> String {
    let n = |k: &str| c[k].as_u64().unwrap_or(0);
    let mut out = format!(
        "{}: {} of {} translated",
        c["lang"].as_str().unwrap_or("?"),
        n("translated") + n("stand_in"),
        n("count")
    );
    for (k, label) in [
        ("stand_in", "by a stand-in"),
        ("stale", "stale"),
        ("missing", "missing"),
        ("gone", "rows of lines gone"),
    ] {
        if n(k) > 0 {
            out += &format!(", {} {label}", n(k));
        }
    }
    if let Some(p) = c["problems"].as_array().filter(|p| !p.is_empty()) {
        out += &format!(", {} problems", p.len());
    }
    out
}

/// The ids and texts the tables translate, by id (the editor's lookups).
pub fn by_id(sources: &[Source]) -> BTreeMap<&str, &Source> {
    sources.iter().map(|s| (s.id.as_str(), s)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plural_and_ordinal_categories_follow_each_language() {
        let p = |l: &str, ns: &[f64]| ns.iter().map(|n| plural(l, *n)).collect::<Vec<_>>();
        assert_eq!(
            p("en", &[0.0, 1.0, 2.0, 1.5]),
            ["other", "one", "other", "other"]
        );
        assert_eq!(p("de-AT", &[1.0, 21.0]), ["one", "other"]);
        assert_eq!(
            p("fr", &[0.0, 1.0, 1.5, 2.0]),
            ["one", "one", "one", "other"]
        );
        assert_eq!(p("pt-PT", &[0.0, 1.0]), ["other", "one"]);
        assert_eq!(
            p("ru", &[1.0, 21.0, 11.0, 2.0, 22.0, 12.0, 5.0, 1.5]),
            ["one", "one", "many", "few", "few", "many", "many", "other"]
        );
        assert_eq!(
            p("pl", &[1.0, 2.0, 12.0, 22.0, 5.0, 21.0]),
            ["one", "few", "many", "few", "many", "many"]
        );
        assert_eq!(
            p("cs", &[1.0, 3.0, 5.0, 0.5]),
            ["one", "few", "other", "many"]
        );
        assert_eq!(
            p("ar", &[0.0, 1.0, 2.0, 3.0, 11.0, 100.0]),
            ["zero", "one", "two", "few", "many", "other"]
        );
        assert_eq!(p("ja", &[1.0]), ["other"]);
        let o: Vec<&str> = [1, 2, 3, 4, 11, 12, 13, 21, 22, 23, 101, 111]
            .iter()
            .map(|n| ordinal("en", *n as f64))
            .collect();
        assert_eq!(
            o,
            [
                "one", "two", "few", "other", "other", "other", "other", "one", "two", "few",
                "one", "other"
            ]
        );
    }

    #[test]
    fn values_go_where_the_translator_put_them_and_markup_picks_its_words() {
        let src = "{$a} gave {$b} a coin.";
        let vals = ["Ada".to_string(), "Bo".to_string()];
        assert_eq!(render(src, src, &vals, "en", true), "Ada gave Bo a coin.");
        assert_eq!(
            render("{$b} bekam von {$a} eine Münze.", src, &vals, "de", false),
            "Bo bekam von Ada eine Münze."
        );
        assert_eq!(render("{1} <- {0}", src, &vals, "de", false), "Bo <- Ada");
        assert_eq!(
            render("{$c}", src, &vals, "de", false),
            "{$c}",
            "unknown: kept"
        );
        // Escapes, and a [ that isn't markup.
        let src = r"\{not a value\} [x] {$n}";
        assert_eq!(
            render(src, src, &["3".into()], "en", true),
            "{not a value} [x] 3"
        );
        // Plural by the language's rule, % for the value, select by the value.
        let src = r#"[plural value={$n} one="% wolf" other="% wolves" /] [select value={$g} m="him" f="her" other="them" /]"#;
        let r = |n: &str, g: &str| render(src, src, &[n.into(), g.into()], "en", true);
        assert_eq!(r("1", "f"), "1 wolf her");
        assert_eq!(r("4", "x"), "4 wolves them");
        let ru =
            r#"[plural value={$n} one="% волк" few="% волка" many="% волков" other="% волка" /]"#;
        let r = |n: &str| render(ru, src, &[n.into(), "".into()], "ru", false);
        assert_eq!(
            [r("21"), r("3"), r("11")],
            ["21 волк", "3 волка", "11 волков"]
        );
        // Ordinals.
        let src = r#"You came [ordinal value={$p} one="%st" two="%nd" few="%rd" other="%th" /]."#;
        assert_eq!(
            render(src, src, &["22".into()], "en", true),
            "You came 22nd."
        );
        // Not closed: as written, its value still read in order.
        let src = r#"[plural value={$n} one="x" {$m}"#;
        assert_eq!(
            render(src, src, &["1".into(), "2".into()], "en", true),
            r#"[plural value=1 one="x" 2"#
        );
    }

    #[test]
    fn the_pseudo_language_keeps_values_and_grows_by_the_table() {
        assert_eq!(expansion(5), 10);
        assert_eq!(expansion(20), 20);
        assert_eq!(expansion(100), 30);
        let p = pseudo("Hello, {$name}! [plural value={$n} one=\"% cat\" other=\"% cats\" /]");
        assert!(
            p.starts_with("[Ĥéļļö, {$name}! [plural value={$n} one=\"% çåţ\" other=\"% çåţš\" /]"),
            "{p}"
        );
        assert!(p.ends_with("~]"), "{p}");
        let src = "Hello, {$name}!";
        let shown = render(&pseudo(src), src, &["Ada".into()], "en", true);
        assert!(shown.starts_with("[Ĥéļļö, Ada! ~"), "{shown}");
        assert_eq!(pseudo("Go").chars().filter(|c| *c == '~').count(), 4);
    }

    #[test]
    fn ids_by_place_and_language_fallbacks() {
        assert!(positional("dialogue/a.yarn:Start:L12"));
        assert!(positional("quest:rat:job:0"));
        assert!(!positional("a1b2c3d4"));
        assert!(!positional("quest:rat:job:log"));
        assert!(!positional("name:Lisa"));
        assert_eq!(chain("zh-Hans-CN"), ["zh-Hans-CN", "zh-Hans", "zh"]);
        assert_eq!(chain("pt_BR"), ["pt-BR", "pt"]);
        assert!(check_code("../x").is_err());
        assert!(check_code("pt-BR").is_ok());
        assert_eq!(
            check("{$a} {$b}", "{$b}"),
            ["the translation leaves out {$a}, which the game fills in"]
        );
        assert_eq!(
            check(
                "[plural value={$n} one=\"a\" other=\"b\" /]",
                "[plural value={$n} one=\"a\""
            ),
            ["a [plural …] isn't closed with /]"]
        );
    }

    #[test]
    fn a_table_falls_back_to_its_parent_language_then_as_written() {
        let row = |id: &str, text: &str, src: &str| Row {
            id: id.into(),
            text: text.into(),
            lock: lock_of(src),
            ..Default::default()
        };
        let br = Table {
            lang: "pt-BR".into(),
            rows: [("a".to_string(), row("a", "Oi", "Hi"))].into(),
        };
        let pt = Table {
            lang: "pt".into(),
            rows: [
                ("a".to_string(), row("a", "Olá", "Hi")),
                ("b".to_string(), row("b", "Adeus", "Bye")),
                ("L".to_string(), row("x.yarn:N:L3", "Velho", "Old")),
            ]
            .into(),
        };
        let w = Words {
            lang: "pt-BR".into(),
            written: "en".into(),
            stale: true,
            tables: vec![Arc::new(br), Arc::new(pt)],
            ..Default::default()
        };
        assert_eq!(w.find("a", "Hi").text, "Oi");
        let b = w.find("b", "Bye");
        assert_eq!(
            (b.text.as_str(), b.found, b.lang.as_str()),
            ("Adeus", Found::Translated, "pt")
        );
        assert_eq!(w.find("c", "Cat").found, Found::Missing);
        // Stale: shown for an id of its own, not for one by place.
        let mut rows = HashMap::new();
        rows.insert("s".to_string(), row("s", "Antigo", "Old text"));
        rows.insert(
            "x.yarn:N:L3".to_string(),
            row("x.yarn:N:L3", "Velho", "Old"),
        );
        let w = Words {
            tables: vec![Arc::new(Table {
                lang: "pt".into(),
                rows,
            })],
            lang: "pt".into(),
            ..w
        };
        assert_eq!(w.find("s", "New text").found, Found::Stale);
        assert_eq!(w.find("x.yarn:N:L3", "Another line").found, Found::Missing);
        assert_eq!(w.find("x.yarn:N:L3", "Old").text, "Velho");
    }
}
