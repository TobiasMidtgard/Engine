//! Lines as data (scripting-research.md §33): every line of every `.yarn` file, with the stable
//! id a voice, a subtitle and a translation are keyed by, who says it, its mood and how far
//! its writing is.
//!
//! * **Ids.** A line's id is its `#line:` tag (Yarn Spinner's). [`tag_lines`] gives every
//!   line, option and line-group item without one a new id, written into the file, unique in
//!   the project; once written it never changes, whatever happens to the text, so a
//!   translation stays with its line through rewrites. At run time a line's key is
//!   `<file>:<node>:<id>` (engine_world's `SpokenLine::line_id`; Audio plays
//!   `voices/<file>/<node>/<id>.ogg` for it).
//! * **Status.** `#status:stand_in` (a placeholder, not the writer's), `draft`, `written`,
//!   `final` (locked for recording) or `rework` (changed after recording), on the line, else
//!   among its node's `tags:`, else a file tag above the first node (`#status:stand_in`).
//! * **The table** ([`line_table`], `story.lines`): one row per line, as CSV for a recording
//!   script or a translator's sheet. Each row has a `lock`, a hash of its text: comparing a
//!   table with one written before ([`compare`]) lists the lines whose text changed since
//!   (their voice needs recording again), the new ones and the ones gone.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::Path;

use serde::Serialize;

use crate::story::{
    Compiled, DIALOGUE_FOLDER, MOODS, compile_yarn, find_files, normalize_yarn, tag_value,
};

/// How far a line's writing is (`#status:`), from placeholder to locked.
pub const STATUSES: [&str; 5] = ["stand_in", "draft", "written", "final", "rework"];

/// One line of the table.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct LineRow {
    /// Its `#line:` id ("" while it has none).
    pub id: String,
    /// What a `SpokenLine` carries as its `line_id`: `<file>:<node>:<id, else L<line>>`.
    pub key: String,
    /// The `.yarn` file, its node and line.
    pub file: String,
    pub node: String,
    pub line: u32,
    /// "line", "option" (the player's pick) or "group" (one of a line group's).
    pub kind: String,
    /// Who says it: a name, "_" (whoever the player talks to), "player" (an option) or ""
    /// (no speaker).
    pub speaker: String,
    pub text: String,
    /// Its mood tag (`#whisper`), "" for none.
    pub mood: String,
    /// `stand_in`, `draft`, `written`, `final`, `rework`, or "" when not marked.
    pub status: String,
    /// A hash of the text (8 hex digits): it changes when the text does.
    pub lock: String,
    /// The `//` comment right above it.
    pub note: String,
    /// Its other tags.
    pub tags: Vec<String>,
}

/// FNV-1a, 64 bits: a stable hash (the same on every machine and every build).
pub fn fnv(bytes: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in bytes {
        h ^= u64::from(*b);
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    h
}

/// A text's lock: 8 hex digits of its hash.
pub fn lock_of(text: &str) -> String {
    format!("{:08x}", fnv(text.as_bytes()) as u32)
}

fn status_of(tags: &[String]) -> Option<String> {
    if let Some(s) = tag_value(tags, "status") {
        return Some(s.to_string());
    }
    tags.iter()
        .find(|t| STATUSES.contains(&t.as_str()))
        .cloned()
}

/// The rows of one compiled file.
pub fn rows_of(path: &str, c: &Compiled) -> Vec<LineRow> {
    let file_status = status_of(&c.file_tags);
    c.said
        .iter()
        .map(|l| {
            let node = c.nodes.get(l.node);
            let title = node.map(|n| n.title.clone()).unwrap_or_default();
            let status = status_of(&l.tags)
                .or_else(|| node.and_then(|n| status_of(&n.tags)))
                .or_else(|| file_status.clone())
                .unwrap_or_default();
            let id = tag_value(&l.tags, "line").unwrap_or_default().to_string();
            let key = if id.is_empty() {
                format!("{path}:{title}:L{}", l.line)
            } else {
                format!("{path}:{title}:{id}")
            };
            let mood = l
                .tags
                .iter()
                .find(|t| MOODS.contains(&t.as_str()) || t.as_str() == "shout")
                .cloned()
                .unwrap_or_default();
            let tags = l
                .tags
                .iter()
                .filter(|t| **t != mood && !t.starts_with("line:") && !t.starts_with("status:"))
                .cloned()
                .collect();
            LineRow {
                id,
                key,
                file: path.to_string(),
                node: title,
                line: l.line,
                kind: l.kind.to_string(),
                speaker: match l.kind {
                    "option" => "player".into(),
                    _ => l.speaker.clone().unwrap_or_default(),
                },
                text: l.text.clone(),
                mood,
                status,
                lock: lock_of(&l.text),
                note: l.note.clone(),
                tags,
            }
        })
        .collect()
}

/// A problem in the table: (file, line, message).
pub type LineProblem = (String, u32, String);

/// Every line of every `.yarn` file under `root/dialogue` (or only `file`), and what is wrong
/// with their ids: one used twice in the project.
pub fn line_table(root: &Path, file: Option<&str>) -> (Vec<LineRow>, Vec<LineProblem>) {
    let mut all = Vec::new();
    for f in find_files(root, DIALOGUE_FOLDER, "yarn") {
        let Ok(text) = crate::mods::read(root, &f) else {
            continue;
        };
        let c = compile_yarn(&text, &f);
        all.extend(rows_of(&f, &c));
    }
    let mut problems = Vec::new();
    let mut first: HashMap<&str, &LineRow> = HashMap::new();
    for r in &all {
        if r.id.is_empty() {
            continue;
        }
        if let Some(f) = first.get(r.id.as_str()) {
            // Two in one file are the compiler's problem already.
            if f.file != r.file {
                problems.push((
                    r.file.clone(),
                    r.line,
                    format!(
                        "the line id #line:{} is also {}:{}; each line needs its own",
                        r.id, f.file, f.line
                    ),
                ));
            }
        } else {
            first.insert(&r.id, r);
        }
    }
    if let Some(f) = file {
        let f = normalize_yarn(f);
        all.retain(|r| r.file == f);
        problems.retain(|p| p.0 == f);
    }
    (all, problems)
}

/// A new id for a line: 8 hex digits from where it is and what it says, not in `taken`.
fn new_id(path: &str, node: &str, text: &str, taken: &mut HashSet<String>) -> String {
    for k in 0u32.. {
        let key = format!("{path}\0{node}\0{text}\0{k}");
        let id = format!("{:08x}", fnv(key.as_bytes()) as u32);
        if taken.insert(id.clone()) {
            return id;
        }
    }
    unreachable!()
}

/// `text` (the file at `path`) with a `#line:` id on every line, option and line-group item
/// that has none, and how many it gave. Ids in `taken` are not used (and
/// the new ones are added to it). Nothing else in the file changes.
pub fn tag_yarn(text: &str, path: &str, taken: &mut HashSet<String>) -> (String, usize) {
    let path = normalize_yarn(path);
    let c = compile_yarn(text, &path);
    for l in &c.said {
        if let Some(id) = tag_value(&l.tags, "line") {
            taken.insert(id.to_string());
        }
    }
    let mut want: BTreeMap<u32, (String, String)> = BTreeMap::new();
    for l in &c.said {
        if l.text.trim().is_empty() || tag_value(&l.tags, "line").is_some() {
            continue;
        }
        let node = c
            .nodes
            .get(l.node)
            .map(|n| n.title.clone())
            .unwrap_or_default();
        want.insert(l.line, (node, l.text.clone()));
    }
    if want.is_empty() {
        return (text.to_string(), 0);
    }
    let mut out = String::with_capacity(text.len() + want.len() * 16);
    for (i, raw) in text.split_inclusive('\n').enumerate() {
        let Some((node, said)) = want.get(&(i as u32 + 1)) else {
            out.push_str(raw);
            continue;
        };
        let body = raw.trim_end_matches(['\n', '\r']);
        let end = &raw[body.len()..];
        let id = new_id(&path, node, said, taken);
        out.push_str(body.trim_end());
        out.push_str(" #line:");
        out.push_str(&id);
        out.push_str(end);
    }
    (out, want.len())
}

/// Gives every line without an id one, in every `.yarn` file under `root/dialogue` (or only
/// `file`), and writes the files that changed: (file, lines given ids) for each.
pub fn tag_lines(root: &Path, file: Option<&str>) -> Result<Vec<(String, usize)>, String> {
    let files = find_files(root, DIALOGUE_FOLDER, "yarn");
    // Every id in the project is taken, whichever files are tagged now.
    let mut taken = HashSet::new();
    let mut texts = Vec::new();
    for f in &files {
        // Each layer's own file (the game's, a mod's) is tagged where it is.
        for (_, path) in crate::mods::sources(root, f) {
            let text = std::fs::read_to_string(&path).map_err(|e| format!("{f}: {e}"))?;
            for l in compile_yarn(&text, f).said {
                if let Some(id) = tag_value(&l.tags, "line") {
                    taken.insert(id.to_string());
                }
            }
            texts.push((f.clone(), path, text));
        }
    }
    let only = file.map(normalize_yarn);
    if let Some(o) = &only
        && !files.contains(o)
    {
        return Err(format!("there is no {o} under {DIALOGUE_FOLDER}/"));
    }
    let mut out: Vec<(String, usize)> = Vec::new();
    for (f, path, text) in texts {
        if only.as_ref().is_some_and(|o| *o != f) {
            continue;
        }
        let (new, n) = tag_yarn(&text, &f, &mut taken);
        if n > 0 {
            std::fs::write(&path, new).map_err(|e| format!("{f}: {e}"))?;
        }
        match out.last_mut() {
            Some((g, m)) if *g == f => *m += n,
            _ => out.push((f, n)),
        }
    }
    Ok(out)
}

// --------------------------------------------------------------------------------- csv

/// The table's columns, in order.
pub const COLUMNS: [&str; 11] = [
    "id", "speaker", "text", "mood", "status", "file", "node", "line", "kind", "lock", "note",
];

pub(crate) fn field(s: &str) -> String {
    if s.contains([',', '"', '\n', '\r']) {
        format!("\"{}\"", s.replace('"', "\"\""))
    } else {
        s.to_string()
    }
}

/// The table as CSV (RFC 4180), a header row first: what a spreadsheet, a recording script
/// or a translation tool reads.
pub fn to_csv(rows: &[LineRow]) -> String {
    let mut out = COLUMNS.join(",");
    out.push('\n');
    for r in rows {
        let line = r.line.to_string();
        let cells = [
            &r.id, &r.speaker, &r.text, &r.mood, &r.status, &r.file, &r.node, &line, &r.kind,
            &r.lock, &r.note,
        ];
        let cells: Vec<String> = cells.iter().map(|c| field(c)).collect();
        out.push_str(&cells.join(","));
        out.push('\n');
    }
    out
}

/// Reads CSV (quoted fields, doubled quotes, line breaks inside quotes) into rows of cells.
pub fn parse_csv(text: &str) -> Vec<Vec<String>> {
    let mut rows = Vec::new();
    let mut row = Vec::new();
    let mut cell = String::new();
    let mut quoted = false;
    let mut chars = text.chars().peekable();
    while let Some(ch) = chars.next() {
        if quoted {
            if ch == '"' {
                if chars.peek() == Some(&'"') {
                    cell.push('"');
                    chars.next();
                } else {
                    quoted = false;
                }
            } else {
                cell.push(ch);
            }
            continue;
        }
        match ch {
            '"' => quoted = true,
            ',' => row.push(std::mem::take(&mut cell)),
            '\r' => {}
            '\n' => {
                row.push(std::mem::take(&mut cell));
                rows.push(std::mem::take(&mut row));
            }
            c => cell.push(c),
        }
    }
    if !cell.is_empty() || !row.is_empty() {
        row.push(cell);
        rows.push(row);
    }
    rows
}

/// What changed since a table written before (`old`, CSV with at least `id` and `lock` or
/// `text` columns): lines whose text changed (their voice and translations are out of date),
/// lines new since, ids gone.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Changes {
    pub changed: Vec<String>,
    pub new: Vec<String>,
    pub gone: Vec<String>,
}

pub fn compare(rows: &[LineRow], old: &str) -> Result<Changes, String> {
    let table = parse_csv(old);
    let Some(head) = table.first() else {
        return Err("the old table is empty".into());
    };
    let col = |name: &str| head.iter().position(|h| h.trim() == name);
    let id_at = col("id").ok_or("the old table has no id column")?;
    let lock_at = col("lock");
    let text_at = col("text");
    if lock_at.is_none() && text_at.is_none() {
        return Err("the old table has neither a lock nor a text column".into());
    }
    let mut before: HashMap<String, String> = HashMap::new();
    for r in &table[1..] {
        let Some(id) = r.get(id_at).filter(|s| !s.is_empty()) else {
            continue;
        };
        let lock = match (
            lock_at.and_then(|i| r.get(i)),
            text_at.and_then(|i| r.get(i)),
        ) {
            (Some(l), _) if !l.is_empty() => l.clone(),
            (_, Some(t)) => lock_of(t),
            _ => String::new(),
        };
        before.insert(id.clone(), lock);
    }
    let mut out = Changes::default();
    let mut now = HashSet::new();
    for r in rows.iter().filter(|r| !r.id.is_empty()) {
        now.insert(r.id.as_str());
        match before.get(&r.id) {
            None => out.new.push(r.id.clone()),
            Some(l) if *l != r.lock => out.changed.push(r.id.clone()),
            Some(_) => {}
        }
    }
    let mut gone: Vec<String> = before
        .keys()
        .filter(|k| !now.contains(k.as_str()))
        .cloned()
        .collect();
    gone.sort();
    out.gone = gone;
    Ok(out)
}

// --------------------------------------------------------------------------------- APIs

pub(crate) fn register(app: &mut engine_core::App) {
    use serde_json::{Value as Json, json};
    app.register_api(
        "story.lines",
        "Every line of the game's .yarn files, for voices, subtitles and translation: {file: \
         \"dialogue/valley/courier\" (only it), speaker, status, csv: \"dialogue/lines.csv\" \
         (also writes the table there), since: \"dialogue/lines.csv\" (compares with a table \
         written before: the lines whose text changed since, the new ones, the ones gone)}. \
         Each line: id (its #line: tag), key (a SpokenLine's line_id), speaker, text, mood, \
         status (stand_in, draft, written, final, rework), file, node, line, kind, lock (a \
         hash of its text), note. Also counts by status and speaker, lines without an id, and \
         problems with ids.",
        r#"{"file": "dialogue/valley/courier"}"#,
        |world, args| {
            let root = crate::scripts_root(world);
            let s = |k: &str| args.get(k).and_then(Json::as_str).map(str::to_string);
            let (mut rows, problems) = line_table(&root, s("file").as_deref());
            if let Some(sp) = s("speaker") {
                rows.retain(|r| r.speaker == sp);
            }
            if let Some(st) = s("status") {
                rows.retain(|r| r.status == st);
            }
            let mut by_status: BTreeMap<String, usize> = BTreeMap::new();
            let mut by_speaker: BTreeMap<String, usize> = BTreeMap::new();
            for r in &rows {
                let st = if r.status.is_empty() {
                    "unmarked"
                } else {
                    &r.status
                };
                *by_status.entry(st.to_string()).or_default() += 1;
                if r.kind != "option" {
                    *by_speaker.entry(r.speaker.clone()).or_default() += 1;
                }
            }
            let mut out = json!({
                "count": rows.len(),
                "without_id": rows.iter().filter(|r| r.id.is_empty()).count(),
                "by_status": by_status,
                "by_speaker": by_speaker,
                "problems": problems
                    .iter()
                    .map(|(f, l, m)| json!({"file": f, "line": l, "message": m}))
                    .collect::<Vec<_>>(),
            });
            if let Some(old) = s("since") {
                let text = std::fs::read_to_string(root.join(&old))
                    .map_err(|e| format!("since: {old}: {e}"))?;
                out["since"] =
                    serde_json::to_value(compare(&rows, &text)?).map_err(|e| e.to_string())?;
            }
            if let Some(path) = s("csv") {
                let full = root.join(&path);
                if let Some(dir) = full.parent() {
                    std::fs::create_dir_all(dir).map_err(|e| format!("csv: {e}"))?;
                }
                std::fs::write(&full, to_csv(&rows)).map_err(|e| format!("csv: {path}: {e}"))?;
                out["written"] = json!(path);
            }
            out["lines"] = serde_json::to_value(&rows).map_err(|e| e.to_string())?;
            Ok(out)
        },
    );
    app.register_api(
        "story.tag_lines",
        "Gives every line, option and line-group item of the .yarn files that has no #line: \
         id one (8 hex digits, unique in the project), written into the files: {file: \
         \"dialogue/valley/courier\" (only it)}. An id never changes once written, whatever \
         happens to the text: voices and translations stay with their lines. Returns each \
         file and how many lines it gave ids.",
        r#"{"file": "dialogue/valley/courier"}"#,
        |world, args| {
            let root = crate::scripts_root(world);
            let only = args.get("file").and_then(Json::as_str);
            let done = tag_lines(&root, only)?;
            let total: usize = done.iter().map(|(_, n)| n).sum();
            Ok(json!({
                "tagged": total,
                "files": done
                    .iter()
                    .map(|(f, n)| json!({"file": f, "tagged": n}))
                    .collect::<Vec<_>>(),
            }))
        },
    );
}
