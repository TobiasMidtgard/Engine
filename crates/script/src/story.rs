//! Story: conversations written in Yarn Spinner's language (`.yarn` files), the facts they
//! read and change, and quests (`.quest` files) that move on by themselves when the facts do.
//!
//! A `.yarn` file compiles to Luau ([`compile_yarn`]), one Luau line per Yarn line, so a
//! mistake at run time points at the `.yarn` line. Its nodes run through a runner in
//! `story.luau`: lines up to the next options or waiting command are shown together (in the
//! UI module's conversation screen when it is there, else in the log) and each option sends
//! its pick back. Facts are one table ([`StoryFacts`]): `$name` in Yarn, `facts.name` in
//! scripts, `story.facts` for agents and the editor; what a save keeps. Quests ([`QuestBook`])
//! are data: objectives with `done_when` and `progress` expressions over the facts, ticked
//! every frame and mirrored into the UI's journal and HUD tracker through `quest.*`.

use std::collections::{BTreeMap, HashMap};
use std::path::Path;
use std::time::SystemTime;

use bevy_ecs::prelude::*;
use engine_core::registry::call_api;
use serde::{Deserialize, Serialize};
use serde_json::{Value as Json, json};

use crate::quest_world::{RoleDef, RoleFill, StoryEvent, fill_text};

/// Where dialogue and quest files live in the scripts folder.
pub const DIALOGUE_FOLDER: &str = "dialogue";
pub const QUEST_FOLDER: &str = "quests";

/// Registry name of `story.luau`'s `__story_tick`.
pub(crate) const TICK: &str = "engine.story_tick";
/// Registry name of `story.luau`'s `__quest_event`.
pub(crate) const EVENT: &str = "engine.quest_event";

// ------------------------------------------------------------------------------- facts

/// The story's facts: what has happened, as named values (Yarn's `$variables`, Valve's facts).
/// Read and written by dialogue (`$met_keeper`), scripts (`facts.runes_lit += 1`), quests'
/// conditions and agents (`story.facts`). Also how many times each node has been left
/// (`visited`), and which `<<once>>`s have run.
#[derive(Resource, Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct StoryFacts {
    pub values: BTreeMap<String, Json>,
    /// Times each node (by title) was left.
    pub visits: BTreeMap<String, u32>,
    /// `<<once>>` lines, options and blocks that have run (`file:line`).
    pub once: Vec<String>,
    /// Skill checks rolled (`file:line` of the option): `{"shut": skill}` for a white check
    /// that failed at that skill (open again once it is higher), `{"red": true}` for a red one.
    pub checks: BTreeMap<String, Json>,
    /// Checks failed in a row (each is +1 luck on the next, while luck is on).
    pub luck: u32,
    /// Changes whenever any of it does.
    #[serde(skip)]
    pub version: u64,
}

impl StoryFacts {
    pub fn get(&self, name: &str) -> Option<&Json> {
        self.values.get(name)
    }

    /// Sets a fact (`null` removes it).
    pub fn set(&mut self, name: &str, value: Json) {
        let changed = if value.is_null() {
            self.values.remove(name).is_some()
        } else {
            self.values.insert(name.to_string(), value.clone()) != Some(value)
        };
        if changed {
            self.version += 1;
        }
    }

    /// Sets a fact unless it has a value already (`<<declare>>`, a quest's `facts`).
    pub fn default_to(&mut self, name: &str, value: Json) {
        if !self.values.contains_key(name) {
            self.set(name, value);
        }
    }
}

// ------------------------------------------------------------------------------ checks

/// How skill checks roll (scripting-research.md §29), set by the game or `story.settings`.
#[derive(Resource, Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct StorySettings {
    /// "auto" (engine_rpg's `rpg.check` when it is there, else 2d6), "2d6" (Disco Elysium:
    /// double six passes, double one fails), "d20" (Baldur's Gate 3: a natural 20 passes, a
    /// natural 1 fails) or "rpg" (always `rpg.check`: a shown chance, rolled on d100).
    pub dice: String,
    /// "easy", "normal" or "hard": −2, 0 or +2 on every check's difficulty.
    pub difficulty: String,
    /// +1 on a check for each one failed in a row before it (Karmic Dice, shown).
    pub luck: bool,
    /// The world tied to the UI's map: quests' objectives become map points the compass,
    /// minimap and tracker point at.
    pub map: Option<crate::quest_world::MapLink>,
}

impl Default for StorySettings {
    fn default() -> Self {
        Self {
            dice: "auto".into(),
            difficulty: "normal".into(),
            luck: true,
            map: None,
        }
    }
}

impl StorySettings {
    /// What the difficulty setting adds to every check's difficulty.
    pub fn shift(&self) -> f64 {
        match self.difficulty.as_str() {
            "easy" => -2.0,
            "hard" => 2.0,
            _ => 0.0,
        }
    }
}

/// The chance (0..1) that `dice` ("2d6" or "d20") plus `modifier` reaches `target`, with the
/// automatic pass and fail at the top and bottom of the dice, counted over every way they fall.
pub fn check_chance(dice: &str, modifier: f64, target: f64) -> f64 {
    if dice == "d20" {
        let pass = (1..=20)
            .filter(|&r| r == 20 || (r != 1 && r as f64 + modifier >= target))
            .count();
        return pass as f64 / 20.0;
    }
    let mut pass = 0;
    for a in 1..=6 {
        for b in 1..=6 {
            if (a == 6 && b == 6) || (!(a == 1 && b == 1) && (a + b) as f64 + modifier >= target) {
                pass += 1;
            }
        }
    }
    pass as f64 / 36.0
}

/// A skill name as people read it: "persuade" → "Persuade", "half_truth" → "Half truth".
pub fn skill_title(skill: &str) -> String {
    let s = skill.replace('_', " ");
    let mut c = s.chars();
    match c.next() {
        Some(f) => f.to_uppercase().chain(c).collect(),
        None => String::new(),
    }
}

// ------------------------------------------------------------------------- expressions

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Tok {
    Num(f64),
    Str(String),
    Var(String),
    Ident(String),
    Op(&'static str),
    LParen,
    RParen,
    Comma,
}

pub(crate) fn lex(src: &str) -> Result<Vec<Tok>, String> {
    let c: Vec<char> = src.chars().collect();
    let mut out = Vec::new();
    let mut i = 0;
    let ident = |ch: char| ch.is_alphanumeric() || ch == '_' || ch == '.';
    while i < c.len() {
        let ch = c[i];
        if ch.is_whitespace() {
            i += 1;
            continue;
        }
        if ch.is_ascii_digit() || (ch == '.' && c.get(i + 1).is_some_and(|d| d.is_ascii_digit())) {
            let start = i;
            while i < c.len() && (c[i].is_ascii_digit() || c[i] == '.') {
                i += 1;
            }
            let s: String = c[start..i].iter().collect();
            out.push(Tok::Num(
                s.parse().map_err(|_| format!("{s} is not a number"))?,
            ));
            continue;
        }
        if ch == '"' {
            let mut s = String::new();
            i += 1;
            loop {
                match c.get(i) {
                    None => return Err("a string is missing its closing \"".into()),
                    Some('"') => break,
                    Some('\\') => {
                        match c.get(i + 1) {
                            Some('n') => s.push('\n'),
                            Some(x) => s.push(*x),
                            None => {}
                        }
                        i += 2;
                        continue;
                    }
                    Some(x) => s.push(*x),
                }
                i += 1;
            }
            i += 1;
            out.push(Tok::Str(s));
            continue;
        }
        if ch == '$' {
            let start = i + 1;
            i += 1;
            while i < c.len() && (c[i].is_alphanumeric() || c[i] == '_') {
                i += 1;
            }
            if i == start {
                return Err("a $ with no variable name after it".into());
            }
            out.push(Tok::Var(c[start..i].iter().collect()));
            continue;
        }
        if ch.is_alphabetic() || ch == '_' {
            let start = i;
            while i < c.len() && ident(c[i]) {
                i += 1;
            }
            let word: String = c[start..i].iter().collect();
            out.push(match word.as_str() {
                "and" => Tok::Op("and"),
                "or" => Tok::Op("or"),
                "not" => Tok::Op("not"),
                "xor" => Tok::Op("xor"),
                "is" | "eq" => Tok::Op("=="),
                "neq" => Tok::Op("!="),
                "gt" => Tok::Op(">"),
                "lt" => Tok::Op("<"),
                "gte" => Tok::Op(">="),
                "lte" => Tok::Op("<="),
                _ => Tok::Ident(word),
            });
            continue;
        }
        let two: String = c[i..(i + 2).min(c.len())].iter().collect();
        let op2 = ["==", "!=", ">=", "<=", "&&", "||"]
            .into_iter()
            .find(|o| *o == two);
        if let Some(o) = op2 {
            out.push(Tok::Op(match o {
                "&&" => "and",
                "||" => "or",
                o => o,
            }));
            i += 2;
            continue;
        }
        out.push(match ch {
            '(' => Tok::LParen,
            ')' => Tok::RParen,
            ',' => Tok::Comma,
            '>' => Tok::Op(">"),
            '<' => Tok::Op("<"),
            '+' => Tok::Op("+"),
            '-' => Tok::Op("-"),
            '*' => Tok::Op("*"),
            '/' => Tok::Op("/"),
            '%' => Tok::Op("%"),
            '!' => Tok::Op("not"),
            '^' => Tok::Op("xor"),
            '=' => Tok::Op("=="),
            other => return Err(format!("'{other}' can't be in an expression")),
        });
        i += 1;
    }
    Ok(out)
}

/// Turns a Yarn expression into Luau: `$x` reads the facts (`F.x`), comparisons and sums treat
/// a fact never set as 0 (`S.lt`, `S.add`), `+` joins text, functions go to the runner.
struct ExprParser {
    toks: Vec<Tok>,
    at: usize,
}

pub(crate) fn binding(op: &str) -> Option<u8> {
    Some(match op {
        "or" => 1,
        "xor" => 2,
        "and" => 3,
        "==" | "!=" => 4,
        "<" | ">" | "<=" | ">=" => 5,
        "+" | "-" => 6,
        "*" | "/" | "%" => 7,
        _ => return None,
    })
}

impl ExprParser {
    fn peek(&self) -> Option<&Tok> {
        self.toks.get(self.at)
    }

    fn next(&mut self) -> Option<Tok> {
        let t = self.toks.get(self.at).cloned();
        self.at += 1;
        t
    }

    fn expr(&mut self, min: u8) -> Result<String, String> {
        let mut left = self.unary()?;
        while let Some(Tok::Op(op)) = self.peek() {
            let op = *op;
            let Some(bp) = binding(op) else {
                break;
            };
            if bp < min {
                break;
            }
            self.at += 1;
            let right = self.expr(bp + 1)?;
            left = match op {
                "or" => format!("({left} or {right})"),
                "and" => format!("({left} and {right})"),
                "xor" => format!("S.xor({left}, {right})"),
                "==" => format!("S.eq({left}, {right})"),
                "!=" => format!("(not S.eq({left}, {right}))"),
                "<" => format!("S.lt({left}, {right})"),
                ">" => format!("S.lt({right}, {left})"),
                "<=" => format!("S.le({left}, {right})"),
                ">=" => format!("S.le({right}, {left})"),
                "+" => format!("S.add({left}, {right})"),
                "-" => format!("S.sub({left}, {right})"),
                "*" => format!("S.mul({left}, {right})"),
                "/" => format!("S.div({left}, {right})"),
                _ => format!("S.mod({left}, {right})"),
            };
        }
        Ok(left)
    }

    fn unary(&mut self) -> Result<String, String> {
        match self.peek() {
            Some(Tok::Op("not")) => {
                self.at += 1;
                Ok(format!("(not {})", self.expr(8)?))
            }
            Some(Tok::Op("-")) => {
                self.at += 1;
                Ok(format!("S.neg({})", self.expr(8)?))
            }
            _ => self.primary(),
        }
    }

    fn primary(&mut self) -> Result<String, String> {
        match self.next() {
            Some(Tok::Num(n)) => Ok(lua_num(n)),
            Some(Tok::Str(s)) => Ok(lua_str(&s)),
            Some(Tok::Var(v)) => Ok(format!("F[{}]", lua_str(&v))),
            Some(Tok::Ident(w)) => match w.as_str() {
                "true" => Ok("true".into()),
                "false" => Ok("false".into()),
                "null" | "nil" => Ok("nil".into()),
                _ if self.peek() == Some(&Tok::LParen) => {
                    self.at += 1;
                    let mut args = Vec::new();
                    if self.peek() == Some(&Tok::RParen) {
                        self.at += 1;
                    } else {
                        loop {
                            args.push(self.expr(0)?);
                            match self.next() {
                                Some(Tok::Comma) => continue,
                                Some(Tok::RParen) => break,
                                _ => return Err(format!("{w}( is missing its )")),
                            }
                        }
                    }
                    let mut call = format!("S:call({}", lua_str(&w));
                    for a in args {
                        call.push_str(", ");
                        call.push_str(&a);
                    }
                    call.push(')');
                    Ok(call)
                }
                _ => Err(format!(
                    "'{w}' isn't a value: variables start with $ (${w}), text goes in quotes"
                )),
            },
            Some(Tok::LParen) => {
                let e = self.expr(0)?;
                match self.next() {
                    Some(Tok::RParen) => Ok(format!("({e})")),
                    _ => Err("a ( is missing its )".into()),
                }
            }
            Some(t) => Err(format!("unexpected {}", tok_text(&t))),
            None => Err("the expression ends too soon".into()),
        }
    }
}

fn tok_text(t: &Tok) -> String {
    match t {
        Tok::Num(n) => n.to_string(),
        Tok::Str(s) => format!("\"{s}\""),
        Tok::Var(v) => format!("${v}"),
        Tok::Ident(w) => w.clone(),
        Tok::Op(o) => (*o).to_string(),
        Tok::LParen => "(".into(),
        Tok::RParen => ")".into(),
        Tok::Comma => ",".into(),
    }
}

/// A Yarn expression as Luau (`S` is the runner, `F` the facts).
pub fn compile_expr(src: &str) -> Result<String, String> {
    let toks = lex(src)?;
    if toks.is_empty() {
        return Err("an empty expression".into());
    }
    let mut p = ExprParser { toks, at: 0 };
    let e = p.expr(0)?;
    if let Some(t) = p.peek() {
        return Err(format!("unexpected {} after the expression", tok_text(t)));
    }
    Ok(e)
}

/// How specific a condition is (Yarn's "best" saliency, Valve's rule score): one per
/// comparison or value tested.
fn specificity(src: &str) -> u32 {
    let toks = lex(src).unwrap_or_default();
    1 + toks.iter().filter(|t| matches!(t, Tok::Op("and"))).count() as u32
}

fn lua_num(n: f64) -> String {
    if n.fract() == 0.0 && n.abs() < 1e15 {
        format!("{}", n as i64)
    } else {
        format!("{n}")
    }
}

/// A number as JSON: whole numbers as integers, as Luau's would be.
fn json_num(n: f64) -> Json {
    if n.fract() == 0.0 && n.abs() < 1e15 {
        json!(n as i64)
    } else {
        json!(n)
    }
}

/// A Luau string literal.
pub fn lua_str(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => {}
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

// --------------------------------------------------------------------------- the file

/// A problem in a `.yarn` or `.quest` file.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Problem {
    pub line: u32,
    pub message: String,
}

/// What the editor draws of a node.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct NodeInfo {
    pub title: String,
    /// The `title:` line and the `===` line.
    pub line: u32,
    pub end_line: u32,
    pub when: Vec<String>,
    pub tags: Vec<String>,
    /// `topic: Ask about the wolves`: offered in `<<topics>>` lists while its `when:` holds.
    pub topic: Option<String>,
    /// `position: x,y` from the header (Yarn's editors keep it there).
    pub position: Option<(f32, f32)>,
    /// Its lines and options, in order, as written (`Keeper: Welcome.`, `-> Ask`).
    pub lines: Vec<(u32, String)>,
    /// Where it goes: (target, how: "jump", "detour" or an option's text, line).
    pub links: Vec<(String, String, u32)>,
    /// Its options, with the spot each is walked to (`#spot:name`).
    pub options: Vec<OptionInfo>,
}

/// An option, for the editor (the plan of a choice made by walking).
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct OptionInfo {
    /// The line of the first option of its set (options shown together).
    pub set: u32,
    pub line: u32,
    pub text: String,
    /// `#spot:name`: picked by walking to the spot of that name.
    pub spot: Option<String>,
    /// `#fallback`: taken when the time to choose runs out.
    pub fallback: bool,
    /// `#check:skill:difficulty`: a skill check (the skill, its difficulty).
    pub check: Option<(String, f64)>,
    /// `#red`: a red check, rolled once.
    pub red: bool,
}

/// A compiled `.yarn` file.
#[derive(Clone, Debug, Default)]
pub struct Compiled {
    pub luau: String,
    pub nodes: Vec<NodeInfo>,
    /// `<<declare>>`d facts and their starting values.
    pub declares: Vec<(String, Json)>,
    pub problems: Vec<Problem>,
    /// Every line, option and line-group item, as written (the line table's rows: voices,
    /// subtitles, translation; [`crate::lines`]).
    pub said: Vec<SaidLine>,
    /// File tags: `#status:stand_in` lines above the first node (Yarn Spinner's file tags).
    pub file_tags: Vec<String>,
}

/// A line of a `.yarn` file that is said or picked: a line, an option or a line group's item.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct SaidLine {
    pub line: u32,
    /// Its node, an index into [`Compiled::nodes`].
    pub node: usize,
    /// "line", "option" or "group".
    pub kind: &'static str,
    pub speaker: Option<String>,
    pub text: String,
    pub tags: Vec<String>,
    /// The `//` comment lines right above it (a note for the actor or the translator).
    pub note: String,
}

/// A tag's value among `tags`: `line` of `#line:a1b2c3d4` is "a1b2c3d4".
pub fn tag_value<'a>(tags: &'a [String], key: &str) -> Option<&'a str> {
    tags.iter().find_map(|t| {
        t.strip_prefix(key)
            .and_then(|r| r.strip_prefix(':'))
            .filter(|v| !v.is_empty())
    })
}

/// `persuade:8` → ("persuade", 8).
pub fn parse_check(tag: &str) -> Option<(String, f64)> {
    let (skill, n) = tag.split_once(':')?;
    let ok = !skill.is_empty() && skill.chars().all(|c| c.is_alphanumeric() || c == '_');
    let n = n.trim().parse::<f64>().ok()?;
    ok.then(|| (skill.to_string(), n))
}

/// One line of the body, split up.
#[derive(Clone, Debug)]
enum Body {
    Blank,
    Line {
        speaker: Option<String>,
        text: String,
        cond: Option<String>,
        once: bool,
        tags: Vec<String>,
    },
    Option {
        text: String,
        cond: Option<String>,
        once: bool,
        tags: Vec<String>,
    },
    Group {
        speaker: Option<String>,
        text: String,
        cond: Option<String>,
        once: bool,
        tags: Vec<String>,
    },
    Command(String),
}

/// Splits `text <<if cond>> <<once>> #tag #tag` into its parts.
fn split_line(raw: &str) -> (String, Option<String>, bool, Vec<String>) {
    let mut text = raw.to_string();
    let mut tags = Vec::new();
    // Tags: `#word` at the end, outside braces.
    loop {
        let t = text.trim_end();
        let Some(i) = t.rfind('#') else {
            break;
        };
        let tag = &t[i + 1..];
        let open = t[..i].matches('{').count() > t[..i].matches('}').count();
        if tag.is_empty() || tag.contains(char::is_whitespace) || open {
            break;
        }
        if i > 0 && !t[..i].ends_with(char::is_whitespace) {
            break;
        }
        tags.insert(0, tag.to_string());
        text = t[..i].to_string();
    }
    let mut cond = None;
    let mut once = false;
    loop {
        let t = text.trim_end();
        if !t.ends_with(">>") {
            break;
        }
        let Some(i) = t.rfind("<<") else {
            break;
        };
        let inner = t[i + 2..t.len() - 2].trim();
        if let Some(c) = inner.strip_prefix("if ") {
            cond = Some(c.trim().to_string());
        } else if inner == "once" {
            once = true;
        } else if let Some(c) = inner.strip_prefix("once if ") {
            once = true;
            cond = Some(c.trim().to_string());
        } else {
            break;
        }
        text = t[..i].to_string();
    }
    (text.trim().to_string(), cond, once, tags)
}

/// `Speaker: text` (a name before the first colon, without markup in it).
fn split_speaker(text: &str) -> (Option<String>, String) {
    if let Some(i) = text.find(':') {
        let name = text[..i].trim();
        let ok = !name.is_empty()
            && name.chars().count() <= 40
            && !name.contains(['{', '}', '<', '>', '[', ']', '#', '"', '$']);
        if ok && text[i + 1..].starts_with(char::is_whitespace) {
            return (Some(name.to_string()), text[i + 1..].trim().to_string());
        }
    }
    (None, text.to_string())
}

fn classify(trimmed: &str) -> Body {
    if trimmed.is_empty() || trimmed.starts_with("//") {
        return Body::Blank;
    }
    if let Some(rest) = trimmed.strip_prefix("->") {
        let (text, cond, once, tags) = split_line(rest);
        return Body::Option {
            text,
            cond,
            once,
            tags,
        };
    }
    if let Some(rest) = trimmed.strip_prefix("=>") {
        let (text, cond, once, tags) = split_line(rest);
        let (speaker, text) = split_speaker(&text);
        return Body::Group {
            speaker,
            text,
            cond,
            once,
            tags,
        };
    }
    if trimmed.starts_with("<<") && trimmed.ends_with(">>") && trimmed.matches("<<").count() == 1 {
        return Body::Command(trimmed[2..trimmed.len() - 2].trim().to_string());
    }
    let (text, cond, once, tags) = split_line(trimmed);
    let (speaker, text) = split_speaker(&text);
    Body::Line {
        speaker,
        text,
        cond,
        once,
        tags,
    }
}

fn indent_of(line: &str) -> usize {
    let mut n = 0;
    for ch in line.chars() {
        match ch {
            ' ' => n += 1,
            '\t' => n += 4,
            _ => break,
        }
    }
    n
}

/// A said text's `{expressions}` as Luau, in order, each as text (`S.text(...)`).
fn interpolate_values(text: &str) -> Result<Vec<String>, String> {
    let mut vals = Vec::new();
    let mut chars = text.chars();
    while let Some(ch) = chars.next() {
        match ch {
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
                if !closed {
                    return Err("a { in the text is missing its }".into());
                }
                vals.push(format!("S.text({})", compile_expr(&inner)?));
            }
            _ => {}
        }
    }
    Ok(vals)
}

/// A said text (a line, an option, a line group's item) as Luau: `S:tr(id, "as written",
/// {values})`, which puts it in the language shown and fills its values in
/// ([`crate::translate::say`]). `id` is its id in the translation tables.
fn said_lua(text: &str, id: &str) -> Result<String, String> {
    let vals = interpolate_values(text)?;
    let vals = if vals.is_empty() {
        "nil".to_string()
    } else {
        format!("{{{}}}", vals.join(", "))
    };
    Ok(format!("S:tr({}, {}, {vals})", lua_str(id), lua_str(text)))
}

fn tags_lua(tags: &[String]) -> String {
    if tags.is_empty() {
        return "nil".into();
    }
    let items: Vec<String> = tags.iter().map(|t| lua_str(t)).collect();
    format!("{{{}}}", items.join(", "))
}

/// The Luau text, a slot per source line (code for line N goes on line N).
struct Out {
    slots: Vec<String>,
    /// The last line written to (code is never put before it, so it runs in order).
    cur: usize,
}

impl Out {
    fn put(&mut self, line: u32, code: &str) {
        let at = (line as usize).max(self.cur).max(1);
        while self.slots.len() < at {
            self.slots.push(String::new());
        }
        let slot = &mut self.slots[at - 1];
        if !slot.is_empty() {
            slot.push(' ');
        }
        slot.push_str(code);
        self.cur = at;
    }
}

/// An open block in a node body.
enum Open {
    /// `<<if>>` or `<<once>>`: whether `<<else>>` was seen.
    If { line: u32, once: bool },
    /// Options (or a line group) at this indent, inside an item's body now; `start` is the
    /// first one's line.
    Choices {
        indent: usize,
        group: bool,
        start: u32,
    },
}

/// The compiled module's first statement.
const HEAD: &str = "local __nodes, __declares = {}, {}";

/// Compiles a `.yarn` file to a Luau module: `return { nodes = { {title, when, score, run}... },
/// declares = {...} }`.
pub fn compile_yarn(text: &str, path: &str) -> Compiled {
    let mut out = Out {
        slots: Vec::new(),
        cur: 0,
    };
    let mut nodes = Vec::new();
    let mut declares = Vec::new();
    let mut problems = Vec::new();
    let mut said: Vec<SaidLine> = Vec::new();
    let mut file_tags = Vec::new();
    let lines: Vec<&str> = text.lines().collect();
    out.put(1, HEAD);
    let mut i = 0;
    while i < lines.len() {
        // Headers.
        let mut info = NodeInfo {
            line: i as u32 + 1,
            ..Default::default()
        };
        let mut when = Vec::new();
        let mut header_start = None;
        while i < lines.len() && lines[i].trim() != "---" {
            let l = lines[i].trim();
            let n = i as u32 + 1;
            if l.is_empty() || l.starts_with("//") {
                i += 1;
                continue;
            }
            // File tags (`#status:stand_in`) above the first node.
            if nodes.is_empty() && header_start.is_none() && l.starts_with('#') {
                file_tags.extend(
                    l.split_whitespace()
                        .filter_map(|t| t.strip_prefix('#'))
                        .filter(|t| !t.is_empty())
                        .map(str::to_string),
                );
                i += 1;
                continue;
            }
            if header_start.is_none() {
                header_start = Some(n);
                info.line = n;
            }
            match l.split_once(':') {
                Some((k, v)) => {
                    let v = v.trim();
                    match k.trim() {
                        "title" => info.title = v.to_string(),
                        "tags" => info.tags = v.split_whitespace().map(str::to_string).collect(),
                        "when" => when.push((n, v.to_string())),
                        "topic" => info.topic = Some(v.to_string()),
                        "position" => {
                            let mut xy = v.split(',').map(|s| s.trim().parse::<f32>());
                            if let (Some(Ok(x)), Some(Ok(y))) = (xy.next(), xy.next()) {
                                info.position = Some((x, y));
                            }
                        }
                        _ => {}
                    }
                }
                None => problems.push(Problem {
                    line: n,
                    message: format!(
                        "'{l}' isn't a header (key: value); a node's body starts after ---"
                    ),
                }),
            }
            i += 1;
        }
        if i >= lines.len() {
            if header_start.is_some() {
                problems.push(Problem {
                    line: info.line,
                    message: "a node's headers with no --- after them".into(),
                });
            }
            break;
        }
        let start_line = i as u32 + 1;
        if info.title.is_empty() {
            problems.push(Problem {
                line: info.line,
                message: "a node with no title: header".into(),
            });
            info.title = format!("Untitled{}", nodes.len() + 1);
        }
        if info.title.contains(char::is_whitespace) {
            problems.push(Problem {
                line: info.line,
                message: format!("the title '{}' has a space in it", info.title),
            });
        }
        // The node's table, its when: conditions on their own lines. A topic's `{values}` are
        // filled in when the topic is offered (`topic_vals`).
        let mut score = 0;
        let topic = match info.topic.as_ref() {
            Some(t) => {
                let vals = match interpolate_values(t) {
                    Ok(v) => v,
                    Err(e) => {
                        problems.push(Problem {
                            line: info.line,
                            message: format!("in the topic: {e}"),
                        });
                        Vec::new()
                    }
                };
                let vals = if vals.is_empty() {
                    String::new()
                } else {
                    format!(
                        "topic_vals = function(S) return {{{}}} end, ",
                        vals.join(", ")
                    )
                };
                format!("topic = {}, {vals}", lua_str(t))
            }
            None => String::new(),
        };
        out.put(
            info.line,
            &format!(
                "__nodes[#__nodes + 1] = {{ title = {}, line = {}, {topic}when = {{",
                lua_str(&info.title),
                info.line,
            ),
        );
        for (n, w) in &when {
            info.when.push(w.clone());
            let code = match w.as_str() {
                "always" => "function() return true end,".to_string(),
                "once" => {
                    score += 1;
                    format!(
                        "function(S) return not S:has_once({}) end,",
                        lua_str(&format!("{path}:{n}"))
                    )
                }
                c => match compile_expr(c) {
                    Ok(e) => {
                        score += specificity(c);
                        format!("function(S, F) return {e} end,")
                    }
                    Err(e) => {
                        problems.push(Problem {
                            line: *n,
                            message: format!("when: {e}"),
                        });
                        "function() return false end,".to_string()
                    }
                },
            };
            out.put(*n, &code);
        }
        let once_keys: Vec<String> = when
            .iter()
            .filter(|(_, w)| w == "once")
            .map(|(n, _)| lua_str(&format!("{path}:{n}")))
            .collect();
        out.put(
            start_line,
            &format!(
                "}}, score = {score}, once = {{{}}}, run = function(S, F)",
                once_keys.join(", ")
            ),
        );
        i += 1;
        // The body.
        let mut stack: Vec<Open> = Vec::new();
        let mut closed = false;
        // `//` comment lines right above a line: its note.
        let mut note: Vec<&str> = Vec::new();
        while i < lines.len() {
            let raw = lines[i];
            let n = i as u32 + 1;
            if let Some(c) = raw.trim().strip_prefix("//") {
                note.push(c.trim());
                i += 1;
                continue;
            }
            if raw.trim().is_empty() {
                note.clear();
            }
            let note_now = std::mem::take(&mut note).join(" ");
            if raw.trim() == "===" {
                close_choices(&mut out, &mut stack, 0, n);
                if let Some(Open::If { line, .. }) =
                    stack.iter().rev().find(|o| matches!(o, Open::If { .. }))
                {
                    problems.push(Problem {
                        line: *line,
                        message: "an <<if>> or <<once>> with no <<endif>> or <<endonce>>".into(),
                    });
                    for _ in stack.iter().filter(|o| matches!(o, Open::If { .. })) {
                        out.put(n, "end");
                    }
                }
                out.put(n, "end }");
                info.end_line = n;
                closed = true;
                i += 1;
                break;
            }
            let body = classify(raw.trim());
            if matches!(body, Body::Blank) {
                i += 1;
                continue;
            }
            let indent = indent_of(raw);
            // Leaving option bodies: a line at or left of the options' own indent.
            let is_item = matches!(body, Body::Option { .. } | Body::Group { .. });
            close_choices(&mut out, &mut stack, indent + usize::from(is_item), n);
            // Options right after a line group at the same indent end it (and the other way
            // round): `=> Back again?` then `-> Ask`.
            let group_item = matches!(body, Body::Group { .. });
            if is_item
                && matches!(stack.last(), Some(Open::Choices { indent: at, group, .. })
                    if *at == indent && *group != group_item)
            {
                close_choices(&mut out, &mut stack, indent, n);
            }
            match body {
                Body::Blank => {}
                Body::Line {
                    speaker,
                    text,
                    cond,
                    once,
                    tags,
                } => {
                    info.lines.push((
                        n,
                        match &speaker {
                            Some(s) => format!("{s}: {text}"),
                            None => text.clone(),
                        },
                    ));
                    said.push(SaidLine {
                        line: n,
                        node: nodes.len(),
                        kind: "line",
                        speaker: speaker.clone(),
                        text: text.clone(),
                        tags: tags.clone(),
                        note: note_now,
                    });
                    let id = crate::translate::row_id(
                        path,
                        &info.title,
                        n,
                        tag_value(&tags, "line").unwrap_or(""),
                    );
                    match said_lua(&text, &id) {
                        Ok(t) => {
                            let call = format!(
                                "S:line({}, {t}, {}, {n})",
                                speaker.as_deref().map_or("nil".into(), lua_str),
                                tags_lua(&tags)
                            );
                            let guard = guard(&cond, once, path, n, &mut problems);
                            match guard {
                                Some(g) => out.put(n, &format!("if {g} then {call} end")),
                                None => out.put(n, &call),
                            }
                        }
                        Err(e) => problems.push(Problem {
                            line: n,
                            message: e,
                        }),
                    }
                }
                Body::Option {
                    text,
                    cond,
                    once,
                    tags,
                } => {
                    info.lines.push((n, format!("-> {text}")));
                    said.push(SaidLine {
                        line: n,
                        node: nodes.len(),
                        kind: "option",
                        speaker: None,
                        text: text.clone(),
                        tags: tags.clone(),
                        note: note_now,
                    });
                    let open = matches!(stack.last(), Some(Open::Choices { indent: at, group: false, .. }) if *at == indent);
                    if open {
                        out.put(n, "end)");
                    } else {
                        out.put(n, "do local __o = S:options()");
                        stack.push(Open::Choices {
                            indent,
                            group: false,
                            start: n,
                        });
                    }
                    let set = match stack.last() {
                        Some(Open::Choices { start, .. }) => *start,
                        _ => n,
                    };
                    let tag = |key: &str| {
                        tags.iter().find_map(|t| {
                            if t == key {
                                Some(String::new())
                            } else {
                                t.strip_prefix(key)
                                    .and_then(|r| r.strip_prefix(':'))
                                    .map(str::to_string)
                            }
                        })
                    };
                    info.options.push(OptionInfo {
                        set,
                        line: n,
                        text: text.clone(),
                        spot: tag("spot").filter(|s| !s.is_empty()),
                        fallback: tag("fallback").is_some(),
                        check: tag("check").and_then(|c| parse_check(&c)),
                        red: tag("red").is_some(),
                    });
                    if let Some(c) = tag("check")
                        && parse_check(&c).is_none()
                    {
                        problems.push(Problem {
                            line: n,
                            message: format!(
                                "#check:{c}: write #check:skill:difficulty, like #check:persuade:8"
                            ),
                        });
                    }
                    let id = crate::translate::row_id(
                        path,
                        &info.title,
                        n,
                        tag_value(&tags, "line").unwrap_or(""),
                    );
                    let t = said_lua(&text, &id).unwrap_or_else(|e| {
                        problems.push(Problem {
                            line: n,
                            message: e,
                        });
                        "\"\"".into()
                    });
                    let ok = match &cond {
                        Some(c) => compile_expr(c).unwrap_or_else(|e| {
                            problems.push(Problem {
                                line: n,
                                message: e,
                            });
                            "false".into()
                        }),
                        None => "true".into(),
                    };
                    let key = if once {
                        lua_str(&format!("{path}:{n}"))
                    } else {
                        "nil".into()
                    };
                    out.put(
                        n,
                        &format!(
                            "__o:add({t}, {ok}, {key}, {}, {n}, function()",
                            tags_lua(&tags)
                        ),
                    );
                }
                Body::Group {
                    speaker,
                    text,
                    cond,
                    once,
                    tags,
                } => {
                    info.lines.push((
                        n,
                        match &speaker {
                            Some(s) => format!("=> {s}: {text}"),
                            None => format!("=> {text}"),
                        },
                    ));
                    said.push(SaidLine {
                        line: n,
                        node: nodes.len(),
                        kind: "group",
                        speaker: speaker.clone(),
                        text: text.clone(),
                        tags: tags.clone(),
                        note: note_now,
                    });
                    let open = matches!(stack.last(), Some(Open::Choices { indent: at, group: true, .. }) if *at == indent);
                    if open {
                        out.put(n, "end)");
                    } else {
                        out.put(n, "do local __g = S:group()");
                        stack.push(Open::Choices {
                            indent,
                            group: true,
                            start: n,
                        });
                    }
                    let score = cond.as_deref().map_or(0, specificity) + u32::from(once);
                    let ok = match &cond {
                        Some(c) => compile_expr(c).unwrap_or_else(|e| {
                            problems.push(Problem {
                                line: n,
                                message: e,
                            });
                            "false".into()
                        }),
                        None => "true".into(),
                    };
                    let key = if once {
                        lua_str(&format!("{path}:{n}"))
                    } else {
                        "nil".into()
                    };
                    let id = crate::translate::row_id(
                        path,
                        &info.title,
                        n,
                        tag_value(&tags, "line").unwrap_or(""),
                    );
                    let t = said_lua(&text, &id).unwrap_or_else(|e| {
                        problems.push(Problem {
                            line: n,
                            message: e,
                        });
                        "\"\"".into()
                    });
                    out.put(
                        n,
                        &format!(
                            "__g:add({ok}, {score}, {key}, {n}, function() S:line({}, {t}, {}, {n})",
                            speaker.as_deref().map_or("nil".into(), lua_str),
                            tags_lua(&tags)
                        ),
                    );
                }
                Body::Command(cmd) => {
                    command(
                        &cmd,
                        n,
                        path,
                        &mut out,
                        &mut stack,
                        &mut info,
                        &mut declares,
                        &mut problems,
                    );
                }
            }
            i += 1;
        }
        if !closed {
            problems.push(Problem {
                line: start_line,
                message: format!("the node '{}' has no === at its end", info.title),
            });
            close_choices(&mut out, &mut stack, 0, lines.len() as u32);
            out.put(lines.len() as u32, "end }");
            info.end_line = lines.len() as u32;
        }
        nodes.push(info);
    }
    out.put(
        lines.len() as u32 + 1,
        "return { nodes = __nodes, declares = __declares }",
    );
    // The declares go on the first line, right after the tables they fill (a node's header
    // may follow on that line).
    let mut decl = String::new();
    for (name, v) in &declares {
        let lit = match v {
            Json::String(s) => lua_str(s),
            Json::Bool(b) => b.to_string(),
            Json::Number(n) => n.to_string(),
            _ => "nil".into(),
        };
        decl.push_str(&format!(" __declares[{}] = {lit}", lua_str(name)));
    }
    out.slots[0].insert_str(HEAD.len(), &decl);
    let mut seen = HashMap::new();
    for n in &nodes {
        if n.when.is_empty()
            && let Some(first) = seen.insert(n.title.clone(), n.line)
        {
            problems.push(Problem {
                line: n.line,
                message: format!(
                    "a second node called '{}' (line {first}); nodes sharing a title need when: \
                     headers",
                    n.title
                ),
            });
        }
    }
    let titles: Vec<&str> = nodes.iter().map(|n| n.title.as_str()).collect();
    for n in &nodes {
        for (target, _, line) in &n.links {
            if !target.starts_with('{') && !titles.contains(&target.as_str()) {
                problems.push(Problem {
                    line: *line,
                    message: format!("there is no node called '{target}' in this file"),
                });
            }
        }
    }
    // `#line:` ids are each line's own (a voice, a subtitle, a translation is keyed by it).
    let mut ids: HashMap<&str, u32> = HashMap::new();
    for l in &said {
        if let Some(id) = tag_value(&l.tags, "line")
            && let Some(first) = ids.insert(id, l.line)
        {
            problems.push(Problem {
                line: l.line,
                message: format!(
                    "the line id #line:{id} is on line {first} too; each line needs its own"
                ),
            });
        }
    }
    Compiled {
        luau: out.slots.join("\n"),
        nodes,
        declares,
        problems,
        said,
        file_tags,
    }
}

/// The `if` guard of a line: its condition and `once`.
fn guard(
    cond: &Option<String>,
    once: bool,
    path: &str,
    n: u32,
    problems: &mut Vec<Problem>,
) -> Option<String> {
    let c = cond.as_ref().map(|c| {
        compile_expr(c).unwrap_or_else(|e| {
            problems.push(Problem {
                line: n,
                message: e,
            });
            "false".into()
        })
    });
    let o = once.then(|| format!("S:once({})", lua_str(&format!("{path}:{n}"))));
    match (c, o) {
        (Some(c), Some(o)) => Some(format!("({c}) and {o}")),
        (Some(c), None) => Some(c),
        (None, Some(o)) => Some(o),
        (None, None) => None,
    }
}

/// Closes the option groups at or right of `indent`: their last body, then the pick.
fn close_choices(out: &mut Out, stack: &mut Vec<Open>, indent: usize, n: u32) {
    while let Some(Open::Choices {
        indent: at, group, ..
    }) = stack.last()
    {
        if *at < indent {
            break;
        }
        let code = if *group {
            "end) local __r = __g:run() if __r then return __r end end"
        } else {
            "end) local __r = __o:pick() if __r then return __r end end"
        };
        // After the last body's code (on its line), before the line that ends the options.
        let line = (out.cur.max(1) as u32).min(n.max(1));
        out.put(line, code);
        stack.pop();
    }
}

#[allow(clippy::too_many_arguments)]
fn command(
    cmd: &str,
    n: u32,
    path: &str,
    out: &mut Out,
    stack: &mut Vec<Open>,
    info: &mut NodeInfo,
    declares: &mut Vec<(String, Json)>,
    problems: &mut Vec<Problem>,
) {
    let (word, rest) = match cmd.split_once(char::is_whitespace) {
        Some((w, r)) => (w, r.trim()),
        None => (cmd, ""),
    };
    let mut err = |m: String| {
        problems.push(Problem {
            line: n,
            message: m,
        })
    };
    let expr = |src: &str, err: &mut dyn FnMut(String)| match compile_expr(src) {
        Ok(e) => e,
        Err(e) => {
            err(e);
            "nil".into()
        }
    };
    match word {
        "set" => {
            let (var, op, value) = match split_assign(rest) {
                Some(x) => x,
                None => {
                    err(format!(
                        "<<set {rest}>>: write <<set $name to value>> (or = value)"
                    ));
                    return;
                }
            };
            let e = expr(&value, &mut err);
            let target = format!("F[{}]", lua_str(&var));
            let code = match op {
                "+=" => format!("{target} = S.add({target}, {e})"),
                "-=" => format!("{target} = S.sub({target}, {e})"),
                "*=" => format!("{target} = S.mul({target}, {e})"),
                "/=" => format!("{target} = S.div({target}, {e})"),
                _ => format!("{target} = {e}"),
            };
            out.put(n, &code);
        }
        "declare" => match split_assign(rest) {
            Some((var, _, value)) => {
                let v = match lex(&value).ok().as_deref() {
                    Some([Tok::Num(x)]) => json_num(*x),
                    Some([Tok::Op("-"), Tok::Num(x)]) => json_num(-x),
                    Some([Tok::Str(s)]) => json!(s),
                    Some([Tok::Ident(b)]) if b == "true" || b == "false" => json!(b == "true"),
                    _ => {
                        err(format!(
                            "<<declare ${var} = {value}>>: the value must be a number, text, true \
                             or false"
                        ));
                        return;
                    }
                };
                declares.push((var, v));
            }
            None => err(format!(
                "<<declare {rest}>>: write <<declare $name = value>>"
            )),
        },
        "if" => {
            let e = expr(rest, &mut err);
            out.put(n, &format!("if {e} then"));
            stack.push(Open::If {
                line: n,
                once: false,
            });
        }
        "elseif" => {
            if !matches!(stack.last(), Some(Open::If { once: false, .. })) {
                err("an <<elseif>> with no <<if>> before it".into());
                return;
            }
            let e = expr(rest, &mut err);
            out.put(n, &format!("elseif {e} then"));
        }
        "else" => {
            if !matches!(stack.last(), Some(Open::If { .. })) {
                err("an <<else>> with no <<if>> or <<once>> before it".into());
                return;
            }
            out.put(n, "else");
        }
        "endif" | "endonce" => {
            if !matches!(stack.last(), Some(Open::If { .. })) {
                err(format!("an <<{word}>> with nothing to end"));
                return;
            }
            stack.pop();
            out.put(n, "end");
        }
        "once" => {
            let key = lua_str(&format!("{path}:{n}"));
            let code = match rest.strip_prefix("if ") {
                Some(c) => format!("if ({}) and S:once({key}) then", expr(c, &mut err)),
                None => format!("if S:once({key}) then"),
            };
            out.put(n, &code);
            stack.push(Open::If {
                line: n,
                once: true,
            });
        }
        "jump" | "detour" => {
            let target = rest.trim();
            if target.is_empty() {
                err(format!("<<{word}>> needs a node's title"));
                return;
            }
            let t = if target.starts_with('{') && target.ends_with('}') {
                format!("S.text({})", expr(&target[1..target.len() - 1], &mut err))
            } else {
                lua_str(target)
            };
            let how = match stack.iter().rev().find_map(|o| match o {
                Open::Choices { group: false, .. } => Some(()),
                _ => None,
            }) {
                Some(()) => info
                    .lines
                    .iter()
                    .rev()
                    .find_map(|(_, l)| l.strip_prefix("-> ").map(str::to_string))
                    .unwrap_or_else(|| word.to_string()),
                None => word.to_string(),
            };
            info.links.push((target.to_string(), how, n));
            if word == "jump" {
                out.put(n, &format!("do return S:jump({t}) end"));
            } else {
                out.put(
                    n,
                    &format!("do local __r = S:detour({t}) if __r then return __r end end"),
                );
            }
        }
        "return" => out.put(n, "do return S:back() end"),
        "stop" => out.put(n, "do return S:stop() end"),
        "wait" => {
            let e = expr(rest, &mut err);
            out.put(n, &format!("S:wait({e}, {n})"));
        }
        _ => {
            let args: Vec<String> = command_args(rest)
                .into_iter()
                .map(|a| match a {
                    Arg::Word(w) => match w.parse::<f64>() {
                        Ok(x) => lua_num(x),
                        Err(_) => match w.as_str() {
                            "true" | "false" => w,
                            _ => lua_str(&w),
                        },
                    },
                    Arg::Quoted(s) => lua_str(&s),
                    Arg::Expr(e) => format!("({})", expr(&e, &mut err)),
                })
                .collect();
            info.lines.push((n, format!("<<{cmd}>>")));
            if (word == "bark" || word == "barks")
                && let Some(target) = rest.split_whitespace().next()
            {
                info.links.push((target.to_string(), word.to_string(), n));
            }
            out.put(
                n,
                &format!(
                    "do local __r = S:command({}, {{{}}}, {n}) if __r then return __r end end",
                    lua_str(word),
                    args.join(", ")
                ),
            );
        }
    }
}

/// `$name to value`, `$name = value`, `$name += value`...
fn split_assign(rest: &str) -> Option<(String, &'static str, String)> {
    let rest = rest.trim();
    let name_end = rest.find(|c: char| !(c.is_alphanumeric() || c == '_' || c == '$'))?;
    let var = rest[..name_end].trim().strip_prefix('$')?.to_string();
    let after = rest[name_end..].trim_start();
    for op in ["+=", "-=", "*=", "/=", "to ", "="] {
        if let Some(v) = after.strip_prefix(op) {
            let op: &'static str = match op {
                "to " | "=" => "=",
                "+=" => "+=",
                "-=" => "-=",
                "*=" => "*=",
                _ => "/=",
            };
            return Some((var, op, v.trim().to_string()));
        }
    }
    None
}

enum Arg {
    Word(String),
    Quoted(String),
    Expr(String),
}

fn command_args(rest: &str) -> Vec<Arg> {
    let mut out = Vec::new();
    let mut chars = rest.chars().peekable();
    while let Some(&c) = chars.peek() {
        if c.is_whitespace() {
            chars.next();
            continue;
        }
        if c == '"' {
            chars.next();
            let mut s = String::new();
            for ch in chars.by_ref() {
                if ch == '"' {
                    break;
                }
                s.push(ch);
            }
            out.push(Arg::Quoted(s));
        } else if c == '{' {
            chars.next();
            let mut s = String::new();
            for ch in chars.by_ref() {
                if ch == '}' {
                    break;
                }
                s.push(ch);
            }
            out.push(Arg::Expr(s));
        } else {
            let mut s = String::new();
            while let Some(&ch) = chars.peek() {
                if ch.is_whitespace() {
                    break;
                }
                s.push(ch);
                chars.next();
            }
            out.push(Arg::Word(s));
        }
    }
    out
}

// ------------------------------------------------------------------------------ files

/// A `.yarn` file as last compiled: its Luau, nodes and problems, and the file's stamp.
pub struct YarnFile {
    pub compiled: Compiled,
    pub version: u64,
    stamp: Option<(SystemTime, u64)>,
}

/// The `.yarn` files conversations have used (compiled once, again when the file changes).
#[derive(Resource, Default)]
pub struct DialogueFiles {
    map: HashMap<String, YarnFile>,
    /// Changes whenever a file is compiled again.
    pub version: u64,
}

/// `dialogue/keeper` -> `dialogue/keeper.yarn`.
pub fn normalize_yarn(path: &str) -> String {
    let mut p = path.trim().replace('\\', "/");
    while let Some(rest) = p.strip_prefix("./") {
        p = rest.to_string();
    }
    let p = p.trim_start_matches('/');
    if p.ends_with(".yarn") {
        p.to_string()
    } else {
        format!("{p}.yarn")
    }
}

/// The first problem in a `.yarn` file's text, as the Scripts tab marks it: (line, message).
pub fn check_yarn(text: &str, path: &str) -> Option<(u32, String)> {
    let c = compile_yarn(text, &normalize_yarn(path));
    c.problems.first().map(|p| (p.line, p.message.clone()))
}

/// The first problem in a `.quest` file's text: bad JSON, or a condition that doesn't parse.
pub fn check_quest(text: &str) -> Option<(u32, String)> {
    let def: QuestDef = match serde_json::from_str(text) {
        Ok(d) => d,
        Err(e) => return Some((e.line() as u32, e.to_string())),
    };
    let line_of = |needle: &str| {
        text.lines()
            .position(|l| l.contains(needle))
            .map_or(0, |i| i as u32 + 1)
    };
    let mut conds: Vec<(&str, &Option<String>)> = vec![
        ("start_when", &def.start_when),
        ("fail_when", &def.fail_when),
    ];
    for o in &def.objectives {
        conds.push(("done_when", &o.done_when));
        conds.push(("progress", &o.progress));
    }
    for st in &def.stages {
        for o in &st.objectives {
            conds.push(("done_when", &o.done_when));
            conds.push(("progress", &o.progress));
        }
        for x in &st.next {
            conds.push(("when", &x.when));
        }
    }
    for (what, c) in conds {
        if let Some(c) = c
            && let Err(e) = compile_expr(c)
        {
            return Some((line_of(c), format!("{what}: {e}")));
        }
    }
    // Exits and `after` that name stages the file hasn't got.
    let names: Vec<&str> = def.stages.iter().map(|s| s.id.as_str()).collect();
    for (k, n) in names.iter().enumerate() {
        if n.is_empty() {
            return Some((line_of("\"stages\""), format!("stage {} has no id", k + 1)));
        }
        if names[..k].contains(n) {
            return Some((
                line_of(&format!("\"{n}\"")),
                format!("two stages are called '{n}'"),
            ));
        }
    }
    for st in &def.stages {
        for t in st.next.iter().flat_map(|x| &x.to).chain(&st.after) {
            if !names.contains(&t.as_str()) {
                return Some((
                    line_of(&format!("\"{t}\"")),
                    format!("stage {}: there is no stage '{t}'", st.id),
                ));
            }
        }
    }
    if let Some(s) = &def.start
        && !names.contains(&s.as_str())
    {
        return Some((
            line_of("\"start\""),
            format!("there is no stage '{s}' to start at"),
        ));
    }
    None
}

impl DialogueFiles {
    /// The file at `path` (in `root`), compiled again if it changed on disk.
    pub fn get(&mut self, root: &Path, path: &str) -> Result<&YarnFile, String> {
        let path = normalize_yarn(path);
        // Through the mods' layers: a mod's nodes replace the game's of their titles.
        let now = crate::mods::stamp(root, &path);
        let fresh = self.map.get(&path).is_some_and(|f| f.stamp == now);
        if !fresh {
            let text = crate::mods::read(root, &path)
                .map_err(|e| format!("{path}: can't read it ({e})"))?;
            self.version += 1;
            let compiled = compile_yarn(&text, &path);
            self.map.insert(
                path.clone(),
                YarnFile {
                    compiled,
                    version: self.version,
                    stamp: now,
                },
            );
        }
        Ok(&self.map[&path])
    }

    /// Compiles `text` as the file at `path` without reading it (the editor, as it edits).
    pub fn put(&mut self, path: &str, text: &str) {
        let path = normalize_yarn(path);
        self.version += 1;
        let compiled = compile_yarn(text, &path);
        self.map.insert(
            path,
            YarnFile {
                compiled,
                version: self.version,
                stamp: None,
            },
        );
    }
}

/// Every file with `ext` under `root/folder`, as paths relative to `root`, sorted: the game's
/// and the mods' laid over it ([`crate::mods`]).
pub fn find_files(root: &Path, folder: &str, ext: &str) -> Vec<String> {
    crate::mods::files(root, folder, ext)
}

// ------------------------------------------------------------------------------ quests

/// One step of a quest (a stage's `objectives`, or a `.quest` file's own).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ObjectiveDef {
    pub text: String,
    /// Done once this is true (`"$runes_lit >= 3"`).
    pub done_when: Option<String>,
    /// How far along it is, counted against `count` (`"$runes_lit"`).
    pub progress: Option<String>,
    pub count: u32,
    pub optional: bool,
    /// The map place it happens at (the UI's map waypoint).
    pub place: String,
    /// Where it happens in the world, marked while it is to be done: an entity's name, a list
    /// of names, or a position `[x, y, z]`.
    pub at: Json,
    /// "Go there": done once the player stands within `radius` meters of the entity of this
    /// name (3 unless given), which is also marked.
    pub reach: Option<String>,
    pub radius: f32,
    /// Counted by story events: each matching event adds its `amount` (1) to the progress,
    /// done at `count` ("kill 3 wolves": `{"event": "kill", "when": "event(\"target\") ==
    /// role(\"pack\")"}`).
    pub on: Option<EventMatch>,
}

/// Which story events count (an objective's `on`) or start a quest (`start_on`): of this
/// kind, when `when` holds (`event("target")` reads the event).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct EventMatch {
    pub event: String,
    pub when: Option<String>,
    /// For `start_on`: the chance it starts on a matching event (1 unless given).
    pub chance: Option<f64>,
}

/// A quest that comes back (a radiant job): inactive again this many game hours after it
/// ends, its roles filled anew and its facts fresh.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct RepeatDef {
    pub after_hours: f64,
    /// At most this many runs (0: no limit).
    pub times: u32,
}

impl ObjectiveDef {
    /// Its condition: `done_when`, else `reach`'s `near(...)`.
    pub fn done_condition(&self) -> Option<String> {
        self.done_when.clone().or_else(|| {
            self.reach
                .as_ref()
                .map(|r| format!("near({}, {})", lua_str(r), self.reach_radius()))
        })
    }

    pub fn reach_radius(&self) -> f32 {
        if self.radius > 0.0 { self.radius } else { 3.0 }
    }

    /// What its marker points at: `at`, else `reach`'s entity.
    pub fn target(&self) -> Json {
        match (&self.at, &self.reach) {
            (Json::Null, Some(r)) => json!(r),
            (at, _) => at.clone(),
        }
    }

    /// [`Self::target`] with `"@role"` names put as what filled them (entity names; a place
    /// role's middle as `{"place": id}`).
    pub fn target_in(&self, roles: &BTreeMap<String, RoleFill>) -> Json {
        let one = |v: &Json| match v.as_str().and_then(|s| s.strip_prefix('@')) {
            Some(r) => match roles.get(r) {
                Some(f) if f.kind == "place" => json!({ "place": f.name }),
                Some(f) => json!(f.name),
                None => Json::Null,
            },
            None => v.clone(),
        };
        match self.target() {
            Json::Array(a) if a.iter().all(Json::is_string) => {
                Json::Array(a.iter().map(one).filter(|v| !v.is_null()).collect())
            }
            t => one(&t),
        }
    }
}

/// Where a stage goes: to `to` (one stage or several, all started) once `when` holds, or with
/// no `when`, once the stage's objectives are done.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ExitDef {
    #[serde(deserialize_with = "one_or_many")]
    pub to: Vec<String>,
    pub when: Option<String>,
}

/// `"a"` or `["a", "b"]`.
pub(crate) fn one_or_many<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Vec<String>, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Names {
        One(String),
        Many(Vec<String>),
    }
    Ok(match Names::deserialize(d)? {
        Names::One(s) => vec![s],
        Names::Many(v) => v,
    })
}

/// A stage of a quest (Skyrim's stages, The Witcher 3's phases): its journal line, its
/// objectives and where it goes next.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct StageDef {
    pub id: String,
    /// The journal's summary from this stage on (Skyrim's log entry).
    pub log: String,
    pub objectives: Vec<ObjectiveDef>,
    /// Its exits, in order: the first whose `when` holds is taken (one without `when` once the
    /// objectives are done). A stage with none completes the quest once its objectives are.
    pub next: Vec<ExitDef>,
    /// It starts only once all of these stages are done (a join).
    pub after: Vec<String>,
    /// Facts set when it starts.
    pub set: BTreeMap<String, Json>,
    /// Starting it completes or fails the quest.
    pub complete: bool,
    pub fail: bool,
    /// A cutscene played as it starts: its path, or `{"path": ..., "at": "Entity name"}`
    /// (played from that entity, as `script.cutscene`'s `at`).
    pub cutscene: Json,
    /// What it does as it starts, in order (Skyrim's stage fragments, as data): bring someone
    /// in (`{"spawn": "Kit Fenn", "at": "tavern.common"}`), take them out, put a script on a
    /// prop, call any API (`{"api": "fire.ignite", "args": {"at": "tavern"}}`), start a scene,
    /// wait to an hour, start a quest. See [`crate::quest_do`].
    #[serde(rename = "do", skip_serializing_if = "Vec::is_empty")]
    pub actions: Vec<Json>,
    /// What ending the quest here pays, instead of the quest's `rewards` (a fail stage pays
    /// only these): see [`crate::standing`].
    #[serde(skip_serializing_if = "Json::is_null")]
    pub rewards: Json,
    /// Where the editor draws its card, `[x, y]`.
    pub position: Option<(f32, f32)>,
}

impl StageDef {
    /// Its cutscene as `script.cutscene` takes it.
    pub fn cutscene_args(&self) -> Option<Json> {
        let (path, at) = match &self.cutscene {
            Json::String(p) => (p.clone(), None),
            Json::Object(o) => (
                o.get("path")?.as_str()?.to_string(),
                o.get("at").and_then(Json::as_str).map(str::to_string),
            ),
            _ => return None,
        };
        let mut a = json!({ "path": path, "play": true });
        if let Some(at) = at {
            a["at"] = json!({ "name": at });
        }
        Some(a)
    }
}

/// A `.quest` file: a quest that moves on by itself as the facts change. Its `stages` are a
/// graph (Skyrim's stages and The Witcher 3's quest graphs, with conditions instead of calls to
/// SetStage); a file with only `objectives` is one stage that completes when they are done.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct QuestDef {
    pub id: String,
    pub title: String,
    /// main, side or contract.
    pub kind: String,
    pub giver: String,
    pub giver_title: String,
    pub giver_portrait: String,
    pub region: String,
    pub summary: String,
    /// Starts by itself once this is true (else from dialogue, a script or the API).
    pub start_when: Option<String>,
    /// Fails once this is true.
    pub fail_when: Option<String>,
    /// Facts it starts with, unless they are set already.
    pub facts: BTreeMap<String, Json>,
    /// Facts it waits for that the game sets, not a conversation, script or stage: name →
    /// who sets it (`"bout_1_won": "the arena's referee, when a fighter yields"`). The loose
    /// ends check ([`crate::loose_ends`]) lists them as asks rather than as errors.
    pub from_game: BTreeMap<String, String>,
    pub objectives: Vec<ObjectiveDef>,
    pub stages: Vec<StageDef>,
    /// The stage it starts at (the first one otherwise).
    pub start: Option<String>,
    /// As the UI's journal shows them (`{"xp": 150}`).
    pub rewards: Json,
    /// Facts set when it is completed.
    pub on_done: BTreeMap<String, Json>,
    /// Facts set when it fails.
    pub on_fail: BTreeMap<String, Json>,
    /// Tracked on the HUD when it starts.
    pub track: bool,
    /// Its people, places and things, filled in order when it starts (Skyrim's aliases).
    pub roles: Vec<RoleDef>,
    /// Starts on a story event of this kind (when its condition holds and its roles fill).
    pub start_on: Option<EventMatch>,
    /// Quests in one pool take turns: of those an event could start, only one does, the one
    /// run least lately (Skyrim's random branch, "do all before repeating"), and none while
    /// one of the pool runs.
    pub pool: String,
    /// Higher goes first when one event could start several.
    pub priority: i32,
    /// Comes back after it ends (a radiant job).
    pub repeat: Option<RepeatDef>,
}

/// The stage a file of plain `objectives` is.
pub const MAIN_STAGE: &str = "main";

impl QuestDef {
    /// Its stages: `stages`, or its `objectives` as one.
    pub fn stage_list(&self) -> Vec<StageDef> {
        if self.stages.is_empty() {
            vec![StageDef {
                id: MAIN_STAGE.into(),
                objectives: self.objectives.clone(),
                ..Default::default()
            }]
        } else {
            self.stages.clone()
        }
    }

    /// Whether it has stages of its own (not only `objectives`).
    pub fn staged(&self) -> bool {
        !self.stages.is_empty()
    }

    pub fn start_stage(&self) -> String {
        self.start.clone().unwrap_or_else(|| {
            self.stages
                .first()
                .map_or_else(|| MAIN_STAGE.to_string(), |s| s.id.clone())
        })
    }

    /// Where each stage's objectives start in the list of them all (`QuestRun::done`).
    pub fn offsets(&self) -> Vec<usize> {
        let mut at = 0;
        self.stage_list()
            .iter()
            .map(|s| {
                let o = at;
                at += s.objectives.len();
                o
            })
            .collect()
    }

    /// Every stage's objectives, in order.
    pub fn all_objectives(&self) -> Vec<ObjectiveDef> {
        self.stage_list()
            .into_iter()
            .flat_map(|s| s.objectives)
            .collect()
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum QuestState {
    #[default]
    Inactive,
    Active,
    Completed,
    Failed,
}

impl QuestState {
    pub fn name(self) -> &'static str {
        match self {
            QuestState::Inactive => "inactive",
            QuestState::Active => "active",
            QuestState::Completed => "completed",
            QuestState::Failed => "failed",
        }
    }
}

/// Where a quest is.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct QuestRun {
    pub state: QuestState,
    /// Each objective of every stage, in order ([`QuestDef::offsets`]).
    pub done: Vec<bool>,
    pub progress: Vec<u32>,
    /// The stages it is in now.
    pub active: Vec<String>,
    /// The stages it went through, in the order they were left (or entered, for an end).
    pub passed: Vec<String>,
    /// What filled its roles when it started.
    pub roles: BTreeMap<String, RoleFill>,
    /// How many times it was started (a job that comes back counts each run).
    pub times: u32,
    /// The game hour it started and ended.
    pub started_at: f64,
    pub ended_at: Option<f64>,
    /// How its earlier runs ended (completed or failed), oldest first.
    pub history: Vec<String>,
    /// What its rewards paid, in words ([`crate::standing`]).
    pub paid: Vec<String>,
    /// The last error evaluating its conditions.
    #[serde(skip)]
    pub error: Option<String>,
}

impl QuestRun {
    /// Whether it has been in `stage` (now or before).
    pub fn reached(&self, stage: &str) -> bool {
        self.active.iter().chain(&self.passed).any(|s| s == stage)
    }
}

/// The quests: their files and where each one is. Saved with the facts.
#[derive(Resource, Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct QuestBook {
    pub runs: BTreeMap<String, QuestRun>,
    /// The story's clock, game hours (until the lead's GameClock: game time × 30, and waits).
    pub hours: f64,
    /// While the planner plays a quest through in a game with a GameClock: the hours its waits
    /// moved the story's clock on past the game's, which doesn't move (the planner puts the
    /// story back afterwards, and no module should catch up on a wait nobody waited).
    #[serde(skip)]
    pub ahead: f64,
    /// Events the quests made (quest_done, quest_failed, stage), sent after the tick.
    #[serde(skip)]
    pub events_out: Vec<StoryEvent>,
    /// The world is tied to the UI's map, so objectives' places are put on it.
    #[serde(skip)]
    pub map_points: bool,
    /// Quests whose `start_when` holds but whose roles can't fill: when to try again (real
    /// seconds) and why.
    #[serde(skip)]
    pub blocked: BTreeMap<String, (f64, String)>,
    #[serde(skip)]
    pub defs: Vec<QuestDef>,
    #[serde(skip)]
    pub problems: Vec<(String, Problem)>,
    /// The quest files' Luau (each condition a function) and its version.
    #[serde(skip)]
    luau: String,
    #[serde(skip)]
    pub version: u64,
    #[serde(skip)]
    stamps: Vec<(String, Option<(SystemTime, u64)>)>,
    #[serde(skip)]
    checked: f64,
    /// Changes for the UI's journal, sent after the frame's tick.
    #[serde(skip)]
    mirror: Vec<(String, Json)>,
    /// The stages started whose `do` is still to be done: (quest, stage, actions).
    #[serde(skip)]
    pub actions: Vec<(String, String, Vec<Json>)>,
    /// The language the journal is in ([`crate::translate`]).
    #[serde(skip)]
    pub words: crate::translate::Words,
}

impl QuestBook {
    pub fn def(&self, id: &str) -> Option<&QuestDef> {
        self.defs.iter().find(|d| d.id == id)
    }

    pub fn state(&self, id: &str) -> QuestState {
        self.runs.get(id).map(|r| r.state).unwrap_or_default()
    }

    /// Reads the quest files under `root` again if any changed.
    pub fn reload(&mut self, root: &Path) {
        let files = find_files(root, QUEST_FOLDER, "quest");
        let stamps: Vec<_> = files
            .iter()
            .map(|f| (f.clone(), crate::mods::stamp(root, f)))
            .collect();
        if stamps == self.stamps && self.version > 0 {
            return;
        }
        self.stamps = stamps;
        self.defs.clear();
        self.problems.clear();
        for f in files {
            // A mod's quest changes merge in field by field, its stages by id.
            let text = crate::mods::read(root, &f).unwrap_or_default();
            match serde_json::from_str::<QuestDef>(&text) {
                Ok(mut d) => {
                    if d.id.is_empty() {
                        d.id = Path::new(&f)
                            .file_stem()
                            .map(|s| s.to_string_lossy().to_string())
                            .unwrap_or_default();
                    }
                    self.defs.push(d);
                }
                Err(e) => self.problems.push((
                    f.clone(),
                    Problem {
                        line: e.line() as u32,
                        message: e.to_string(),
                    },
                )),
            }
        }
        self.compile();
    }

    /// Adds or replaces a quest (tests, agents).
    pub fn put(&mut self, def: QuestDef) {
        self.defs.retain(|d| d.id != def.id);
        self.defs.push(def);
        self.compile();
    }

    fn compile(&mut self) {
        let mut src = String::from("return {\n");
        let cond = |what: &str, e: &Option<String>, id: &str, problems: &mut Vec<_>| match e {
            Some(e) => match compile_expr(e) {
                Ok(c) => format!("{what} = function(S, F) return {c} end, "),
                Err(m) => {
                    problems.push((
                        id.to_string(),
                        Problem {
                            line: 0,
                            message: format!("{what}: {m}"),
                        },
                    ));
                    String::new()
                }
            },
            None => String::new(),
        };
        for d in &self.defs {
            src.push_str(&format!("[{}] = {{ ", lua_str(&d.id)));
            src.push_str(&cond(
                "start_when",
                &d.start_when,
                &d.id,
                &mut self.problems,
            ));
            src.push_str(&cond("fail_when", &d.fail_when, &d.id, &mut self.problems));
            if let Some(m) = &d.start_on {
                let c = cond("start_on", &m.when, &d.id, &mut self.problems);
                if c.is_empty() {
                    src.push_str("start_on = function() return true end, ");
                } else {
                    src.push_str(&c);
                }
            }
            src.push_str("objectives = { ");
            for o in d.all_objectives() {
                src.push_str("{ ");
                if let Some(m) = &o.on {
                    let c = cond("on", &m.when, &d.id, &mut self.problems);
                    if c.is_empty() {
                        src.push_str("on = function() return true end, ");
                    } else {
                        src.push_str(&c);
                    }
                }
                src.push_str(&cond(
                    "done",
                    &o.done_condition(),
                    &d.id,
                    &mut self.problems,
                ));
                src.push_str(&cond("n", &o.progress, &d.id, &mut self.problems));
                src.push_str("}, ");
            }
            // Each stage's exits: their conditions (`false` for one taken when the objectives
            // are done).
            src.push_str("} , stages = { ");
            for st in d.stage_list() {
                src.push_str("{ ");
                for x in &st.next {
                    let c = cond("when", &x.when, &d.id, &mut self.problems);
                    if c.is_empty() {
                        src.push_str("{ when = false }, ");
                    } else {
                        src.push_str(&format!("{{ {c}}}, "));
                    }
                }
                src.push_str("}, ");
            }
            src.push_str("} },\n");
        }
        src.push('}');
        self.luau = src;
        // Never repeats, so a book loaded from a save is compiled into the VM again.
        static VERSIONS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        self.version = VERSIONS.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
    }

    /// Starts a quest with no roles filled (tests; [`start_quest`] fills them from the world):
    /// its facts, then active (and into the journal).
    pub fn start(&mut self, facts: &mut StoryFacts, id: &str) -> Result<(), String> {
        self.start_with(facts, id, BTreeMap::new())
    }

    /// Starts a quest with its roles filled.
    pub fn start_with(
        &mut self,
        facts: &mut StoryFacts,
        id: &str,
        roles: BTreeMap<String, RoleFill>,
    ) -> Result<(), String> {
        let def = self
            .def(id)
            .cloned()
            .ok_or_else(|| format!("there is no quest '{id}' (quests/{id}.quest)"))?;
        if matches!(
            self.state(id),
            QuestState::Active | QuestState::Completed | QuestState::Failed
        ) {
            return Ok(());
        }
        // A job that comes back starts with its facts fresh.
        let old = self.runs.remove(id).unwrap_or_default();
        for (k, v) in &def.facts {
            if def.repeat.is_some() {
                facts.set(k, v.clone());
            } else {
                facts.default_to(k, v.clone());
            }
        }
        let n = def.all_objectives().len();
        self.runs.insert(
            id.to_string(),
            QuestRun {
                state: QuestState::Active,
                done: vec![false; n],
                progress: vec![0; n],
                roles,
                times: old.times + 1,
                started_at: self.hours,
                history: old.history,
                ..Default::default()
            },
        );
        facts.version += 1;
        let mut q = self.ui_quest(&def);
        if def.track || def.kind != "contract" {
            q["track"] = json!(true);
        }
        self.mirror.push(("quest.add".into(), q));
        self.enter(facts, &def, &def.start_stage());
        Ok(())
    }

    /// Starts `stage` of quest `def` (when the stages it waits for are done): its facts, its
    /// journal line, and the quest's end if it is one.
    fn enter(&mut self, facts: &mut StoryFacts, def: &QuestDef, stage: &str) {
        self.enter_as(facts, def, stage, false);
    }

    /// [`Self::enter`]; `by_hand` starts it without waiting for its `after` stages.
    fn enter_as(&mut self, facts: &mut StoryFacts, def: &QuestDef, stage: &str, by_hand: bool) {
        let stages = def.stage_list();
        let Some(st) = stages.iter().find(|s| s.id == stage) else {
            engine_core::log::warn!("quest {}: there is no stage '{stage}'", def.id);
            return;
        };
        let Some(run) = self.runs.get_mut(&def.id) else {
            return;
        };
        if run.state != QuestState::Active
            || run.reached(stage)
            || !(by_hand || st.after.iter().all(|a| run.passed.contains(a)))
        {
            return;
        }
        run.active.push(stage.to_string());
        for (k, v) in &st.set {
            facts.set(k, v.clone());
        }
        facts.version += 1;
        if let Some(c) = st.cutscene_args() {
            self.mirror.push(("script.cutscene".into(), c));
        }
        if !st.actions.is_empty() {
            self.actions
                .push((def.id.clone(), stage.to_string(), st.actions.clone()));
        }
        if st.complete || st.fail {
            run.active.retain(|s| s != stage);
            run.passed.push(stage.to_string());
            self.finish(facts, &def.id, st.fail);
        } else if def.staged() {
            self.mirror.push(("quest.add".into(), self.ui_quest(def)));
        }
    }

    /// Leaves `stage` by `exit` (an index into its `next`), starting where it leads.
    fn leave(&mut self, facts: &mut StoryFacts, def: &QuestDef, stage: &str, exit: Option<usize>) {
        let stages = def.stage_list();
        let Some(run) = self.runs.get_mut(&def.id) else {
            return;
        };
        run.active.retain(|s| s != stage);
        run.passed.push(stage.to_string());
        let to = exit
            .and_then(|k| stages.iter().find(|s| s.id == stage)?.next.get(k))
            .map(|e| e.to.clone())
            .unwrap_or_default();
        if to.is_empty() {
            // An end: nothing after it.
            self.finish(facts, &def.id, false);
            return;
        }
        for t in to {
            self.enter(facts, def, &t);
        }
        if def.staged() && self.state(&def.id) == QuestState::Active {
            self.mirror.push(("quest.add".into(), self.ui_quest(def)));
        }
    }

    /// Puts quest `id` in `stage` by hand (Skyrim's `setstage`, for testing): started if it
    /// wasn't, out of the stages it was in.
    pub fn set_stage(
        &mut self,
        facts: &mut StoryFacts,
        id: &str,
        stage: &str,
    ) -> Result<(), String> {
        let def = self
            .def(id)
            .cloned()
            .ok_or_else(|| format!("there is no quest '{id}'"))?;
        if !def.stage_list().iter().any(|s| s.id == stage) {
            return Err(format!("quest {id} has no stage '{stage}'"));
        }
        if self.state(id) != QuestState::Active {
            self.runs.remove(id);
            self.start(facts, id)?;
        }
        let Some(run) = self.runs.get_mut(id) else {
            return Ok(());
        };
        let was = std::mem::take(&mut run.active);
        run.passed.extend(was);
        run.passed.retain(|s| s != stage);
        self.enter_as(facts, &def, stage, true);
        Ok(())
    }

    /// Ends a quest, setting its `on_done` or `on_fail` facts.
    pub fn finish(&mut self, facts: &mut StoryFacts, id: &str, failed: bool) {
        let Some(def) = self.def(id).cloned() else {
            return;
        };
        let run = self.runs.entry(id.to_string()).or_default();
        if matches!(run.state, QuestState::Completed | QuestState::Failed) {
            return;
        }
        run.state = if failed {
            QuestState::Failed
        } else {
            QuestState::Completed
        };
        if !failed && !def.staged() {
            run.done = vec![true; def.objectives.len()];
        }
        // The stage it ended in: its own rewards, else the quest's (when it was done).
        let end = run.passed.last().cloned().unwrap_or_default();
        run.passed.append(&mut run.active);
        run.ended_at = Some(self.hours);
        run.history.push(run.state.name().to_string());
        if run.history.len() > 20 {
            run.history.remove(0);
        }
        for (k, v) in if failed { &def.on_fail } else { &def.on_done } {
            facts.set(k, v.clone());
        }
        facts.version += 1;
        let mut ev = StoryEvent::new(if failed { "quest_failed" } else { "quest_done" });
        ev.target = id.to_string();
        ev.at = self.hours;
        self.events_out.push(ev);
        // Paid as the stages' steps are done (the planner pays nothing).
        let own = def
            .stage_list()
            .iter()
            .find(|s| s.id == end)
            .map(|s| s.rewards.clone())
            .filter(|r| !r.is_null());
        let rewards = match own {
            Some(r) => Some(r),
            None if !failed && !def.rewards.is_null() => Some(def.rewards.clone()),
            None => None,
        };
        if let Some(r) = rewards {
            self.actions
                .push((id.to_string(), end, vec![json!({ "reward": r })]));
        }
        self.mirror.push((
            "quest.complete".into(),
            json!({ "id": id, "failed": failed }),
        ));
    }

    /// The quest as the UI's journal takes it (`quest.add`), in the language shown.
    fn ui_quest(&self, def: &QuestDef) -> Json {
        let run = self.runs.get(&def.id).cloned().unwrap_or_default();
        let q = &def.id;
        let tr = |key: String, src: &str| self.words.text(&key, src);
        let one = |i: usize, key: String, o: &ObjectiveDef, left: bool| {
            let count = o.count.max(1);
            let done = left || run.done.get(i).copied().unwrap_or(false);
            let progress = if done {
                count
            } else {
                run.progress.get(i).copied().unwrap_or(0).min(count - 1)
            };
            // A map point the quest put up for it, unless it names one.
            let place =
                if o.place.is_empty() && self.map_points && !o.target_in(&run.roles).is_null() {
                    crate::quest_world::poi_id(&def.id, i)
                } else {
                    o.place.clone()
                };
            json!({
                "text": fill_text(&tr(key, &o.text), &run.roles),
                "count": count,
                "progress": progress,
                "optional": o.optional,
                "place": place,
            })
        };
        let (objectives, summary): (Vec<Json>, String) = if def.staged() {
            // The stages it went through (their objectives done), then the ones it is in: the
            // journal shows the way it took. The latest stage's log is its summary.
            let stages = def.stage_list();
            let offsets = def.offsets();
            let mut out = Vec::new();
            let mut log = tr(format!("quest:{q}:summary"), &def.summary);
            for (left, name) in run
                .passed
                .iter()
                .map(|s| (true, s))
                .chain(run.active.iter().map(|s| (false, s)))
            {
                let Some(k) = stages.iter().position(|s| &s.id == name) else {
                    continue;
                };
                if !stages[k].log.is_empty() {
                    log = tr(format!("quest:{q}:{name}:log"), &stages[k].log);
                }
                for (j, o) in stages[k].objectives.iter().enumerate() {
                    if !o.text.is_empty() {
                        out.push(one(
                            offsets[k] + j,
                            format!("quest:{q}:{name}:{j}"),
                            o,
                            left,
                        ));
                    }
                }
            }
            (out, log)
        } else {
            (
                def.objectives
                    .iter()
                    .enumerate()
                    .map(|(i, o)| one(i, format!("quest:{q}:{MAIN_STAGE}:{i}"), o, false))
                    .collect(),
                tr(format!("quest:{q}:summary"), &def.summary),
            )
        };
        let roles = &run.roles;
        json!({
            "id": def.id,
            "title": fill_text(&tr(format!("quest:{q}:title"), &def.title), roles),
            "kind": if def.kind.is_empty() { "main" } else { def.kind.as_str() },
            "giver": fill_text(&tr(format!("quest:{q}:giver"), &def.giver), roles),
            "giver_title": tr(format!("quest:{q}:giver_title"), &def.giver_title),
            "giver_portrait": def.giver_portrait,
            "region": fill_text(&tr(format!("quest:{q}:region"), &def.region), roles),
            "summary": fill_text(&summary, roles),
            "objectives": objectives,
            "rewards": if def.rewards.is_null() { json!({}) } else { def.rewards.clone() },
        })
    }

    /// Sends the journal every running quest again (its language changed).
    pub(crate) fn resend(&mut self) {
        let defs: Vec<QuestDef> = self
            .defs
            .iter()
            .filter(|d| self.state(&d.id) == QuestState::Active)
            .cloned()
            .collect();
        for d in defs {
            let q = self.ui_quest(&d);
            self.mirror.push(("quest.add".into(), q));
        }
    }

    /// Applies what the conditions say now (from `__story_tick`). True when an inactive quest's
    /// `start_when` holds: [`start_quest`] starts it (its roles need the world).
    fn apply(&mut self, facts: &mut StoryFacts, id: &str, eval: &Json) -> bool {
        let Some(def) = self.def(id).cloned() else {
            return false;
        };
        if let Some(e) = eval.get("error").and_then(Json::as_str) {
            let r = self.runs.entry(id.to_string()).or_default();
            if r.error.as_deref() != Some(e) {
                engine_core::log::warn!("quest {id}: {e}");
                r.error = Some(e.to_string());
            }
            return false;
        }
        let state = self.state(id);
        if state == QuestState::Inactive {
            return eval["start"].as_bool() == Some(true);
        }
        if self.state(id) != QuestState::Active {
            return false;
        }
        if eval["fail"].as_bool() == Some(true) {
            self.finish(facts, id, true);
            return false;
        }
        let stages = def.stage_list();
        let offsets = def.offsets();
        let all = def.all_objectives();
        let run = self.runs.get_mut(id).expect("started above");
        run.error = None;
        // The file changed under it (hot reload), or a save from before it had stages.
        run.done.resize(all.len(), false);
        run.progress.resize(all.len(), 0);
        let fresh = run.active.is_empty() && run.passed.is_empty();
        if fresh {
            self.enter(facts, &def, &def.start_stage());
        }
        let run = self.runs.get_mut(id).expect("started above");
        let active = run.active.clone();
        let mut changed = Vec::new();
        for name in &active {
            let Some(k) = stages.iter().position(|s| &s.id == name) else {
                continue;
            };
            for (j, o) in stages[k].objectives.iter().enumerate() {
                let i = offsets[k] + j;
                let count = o.count.max(1);
                let mut n = eval["n"][i].as_f64().unwrap_or(0.0).max(0.0) as u32;
                let mut done = eval["done"][i].as_bool().unwrap_or(false);
                if o.on.is_some() && o.progress.is_none() {
                    // Counted by events ([`Self::count_event`]).
                    n = run.progress[i];
                    done = done || n >= count;
                } else if o.done_condition().is_none() && o.progress.is_some() {
                    done = n >= count;
                }
                // A step once done stays done (the journal never takes it back).
                let done = done || run.done[i];
                if done != run.done[i] || n != run.progress[i] {
                    run.done[i] = done;
                    run.progress[i] = n;
                    changed.push(i);
                }
            }
        }
        if !changed.is_empty() {
            facts.version += 1;
            if def.staged() {
                self.mirror.push(("quest.add".into(), self.ui_quest(&def)));
            } else {
                let run = &self.runs[id];
                for i in changed {
                    let count = all[i].count.max(1);
                    let p = if run.done[i] {
                        count
                    } else {
                        run.progress[i].min(count - 1)
                    };
                    self.mirror.push((
                        "quest.progress".into(),
                        json!({ "id": id, "objective": i, "progress": p }),
                    ));
                }
            }
        }
        // Each stage it is in: the first exit whose condition holds, or once its objectives
        // are done (those it has no condition for only describe the stage), the first exit
        // without one; with no exits at all, the quest is complete.
        for name in active {
            if self.state(id) != QuestState::Active {
                break;
            }
            let Some(k) = stages.iter().position(|s| s.id == name) else {
                continue;
            };
            let st = &stages[k];
            let run = &self.runs[id];
            let done = st.objectives.iter().enumerate().all(|(j, o)| {
                o.optional
                    || run.done[offsets[k] + j]
                    || (def.staged()
                        && o.done_condition().is_none()
                        && o.progress.is_none()
                        && o.on.is_none())
            });
            let by_condition =
                st.next.iter().enumerate().position(|(e, x)| {
                    x.when.is_some() && eval["exits"][k][e].as_bool() == Some(true)
                });
            let exit = by_condition.or_else(|| {
                done.then(|| st.next.iter().position(|x| x.when.is_none()))
                    .flatten()
            });
            if exit.is_some() || (done && st.next.is_empty()) {
                self.leave(facts, &def, &name, exit);
            }
        }
        false
    }

    /// Adds a story event to the objectives it counts (their `on` held for it): `hits` is,
    /// per quest, the objectives (indexes into [`QuestDef::all_objectives`]) it matched.
    pub fn count_event(&mut self, ev: &StoryEvent, id: &str, hits: &[usize]) {
        let Some(def) = self.def(id).cloned() else {
            return;
        };
        let all = def.all_objectives();
        let stages = def.stage_list();
        let offsets = def.offsets();
        let Some(run) = self.runs.get_mut(id) else {
            return;
        };
        if run.state != QuestState::Active {
            return;
        }
        run.progress.resize(all.len(), 0);
        run.done.resize(all.len(), false);
        let mut changed = false;
        for &i in hits {
            // Only objectives of a stage it is in count.
            let open = run.active.iter().any(|a| {
                stages
                    .iter()
                    .position(|s| &s.id == a)
                    .is_some_and(|k| i >= offsets[k] && i < offsets[k] + stages[k].objectives.len())
            });
            if !open || run.done.get(i).copied().unwrap_or(true) {
                continue;
            }
            let add = if ev.amount > 0.0 {
                ev.amount.round() as u32
            } else {
                1
            };
            run.progress[i] = (run.progress[i] + add.max(1)).min(all[i].count.max(1));
            changed = true;
        }
        if changed && def.staged() {
            self.mirror.push(("quest.add".into(), self.ui_quest(&def)));
        } else if changed {
            for &i in hits {
                if let Some(p) = self.runs[id].progress.get(i) {
                    self.mirror.push((
                        "quest.progress".into(),
                        json!({ "id": id, "objective": i, "progress": p }),
                    ));
                }
            }
        }
    }

    /// Jobs that come back: inactive again once their hours are up since they ended.
    pub fn refresh_repeats(&mut self) {
        let hours = self.hours;
        for d in &self.defs {
            let Some(rep) = &d.repeat else {
                continue;
            };
            let Some(run) = self.runs.get_mut(&d.id) else {
                continue;
            };
            let ended = matches!(run.state, QuestState::Completed | QuestState::Failed);
            let ready = run
                .ended_at
                .is_some_and(|t| hours >= t + rep.after_hours.max(0.0));
            if ended && ready && (rep.times == 0 || run.times < rep.times) {
                *run = QuestRun {
                    times: run.times,
                    history: std::mem::take(&mut run.history),
                    ended_at: run.ended_at,
                    ..Default::default()
                };
            }
        }
    }

    /// Drops what was waiting to go to the UI (the planner plays without showing).
    pub fn clear_mirror(&mut self) {
        self.mirror.clear();
        self.events_out.clear();
        self.actions.clear();
    }

    /// Whether quest `id` could start now (inactive, or a job whose time has come).
    pub fn can_start(&self, id: &str) -> bool {
        self.def(id).is_some() && self.state(id) == QuestState::Inactive
    }

    /// Ids worth evaluating: active quests, and inactive ones that start by themselves.
    fn pending(&self) -> Vec<String> {
        self.defs
            .iter()
            .filter(|d| match self.state(&d.id) {
                QuestState::Active => true,
                QuestState::Inactive => d.start_when.is_some(),
                _ => false,
            })
            .map(|d| d.id.clone())
            .collect()
    }
}

// ------------------------------------------------------------------------- conversations

/// How fast the story's own clock runs against the world's (a hurried live run sets it):
/// scenes' timed lines and waits go by that much quicker. 1 is the world's pace.
#[derive(Resource, Clone, Copy, Debug, PartialEq)]
pub struct StoryPace(pub f64);

impl Default for StoryPace {
    fn default() -> Self {
        Self(1.0)
    }
}

/// What a conversation is doing (for the editor and `story.state`).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct RunInfo {
    pub id: u64,
    pub path: String,
    pub node: String,
    /// The `title:` line of the node it is in (which of a node group's nodes).
    pub node_line: u32,
    /// The line shown last.
    pub speaker: String,
    pub text: String,
    /// The options shown now (their text).
    pub options: Vec<String>,
    /// What it waits for: "options", "spots" (a choice made by walking), "reading", "until",
    /// "time" or "".
    pub waiting: String,
    /// The nodes it went through, in order.
    pub taken: Vec<String>,
    /// What was said and picked, in order (the last 60).
    pub lines: Vec<RunLine>,
    pub done: bool,
    pub error: Option<String>,
    /// Barks (`<<barks>>`, `dialogue.bark`): said over the speakers' heads while play goes on.
    pub bark: bool,
    /// A scene (`dialogue.scene`): said in the world while the player walks about.
    pub scene: bool,
    /// Whose line waits for the player to come within earshot ("" when none does).
    pub earshot_of: String,
    /// Where a scene waits for the player to be (`<<wait_near player "tavern.cellar" 2>>`:
    /// the place or person, and how near), "" when it doesn't.
    pub near: String,
    pub near_m: f64,
    /// The node it was started at.
    pub start: String,
    /// What ended it early ("Kit Fenn died").
    pub ended_by: String,
    /// The skill checks among the options shown now.
    pub checks: Vec<CheckInfo>,
    /// Options left out for now: white checks failed, until the skill is higher.
    pub shut: Vec<ShutInfo>,
    /// The last check rolled.
    pub roll: Option<RollInfo>,
    /// Whose conversation it is (its owner's name).
    pub owner: String,
    /// The topics offered now (`<<topics>>`).
    pub topics: Vec<String>,
}

/// A skill check on an option (`#check:persuade:8`), as the player sees it.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct CheckInfo {
    /// The option (1 is the first).
    pub option: usize,
    pub skill: String,
    /// As written, and after the difficulty setting.
    pub difficulty: f64,
    pub target: f64,
    /// The chooser's skill.
    pub value: f64,
    /// Everything else added: (amount, why).
    pub bonuses: Vec<(f64, String)>,
    /// "2d6" or "d20".
    pub dice: String,
    pub chance: f64,
    pub red: bool,
}

/// An option a failed white check keeps shut.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ShutInfo {
    pub text: String,
    pub skill: String,
    /// It opens once the skill is above this.
    pub above: f64,
}

/// A check rolled.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct RollInfo {
    pub skill: String,
    pub option: String,
    /// The dice (none when the result was forced or the conversation screen rolled).
    pub dice: Vec<u32>,
    /// Skill and bonuses.
    pub modifier: f64,
    pub total: f64,
    pub target: f64,
    pub passed: bool,
    /// How it was decided when not by these dice: "forced", "screen".
    pub how: String,
}

/// A line said in a conversation, or an option picked.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct RunLine {
    pub speaker: String,
    pub text: String,
    /// The player picked this option.
    pub choice: bool,
    /// A check's roll (`text` says it; `passed` is how it went).
    pub roll: bool,
    pub passed: bool,
    /// The .yarn line.
    pub line: u32,
}

/// The conversations running, and picks waiting to be taken by them.
#[derive(Resource, Default)]
pub struct StoryRuns {
    pub runs: Vec<RunInfo>,
    picks: HashMap<u64, usize>,
    /// Checks forced to pass or fail with a pick (`story.choose {pass}`).
    forced: HashMap<u64, bool>,
    pub(crate) stops: Vec<u64>,
    /// The last id given out (ids stay unique when Stop drops the script VM).
    next_id: u64,
    /// Changes whenever a run reports.
    pub version: u64,
}

impl StoryRuns {
    pub fn get(&self, id: u64) -> Option<&RunInfo> {
        self.runs.iter().find(|r| r.id == id)
    }

    /// The newest conversation still going (not a bark).
    pub fn current(&self) -> Option<&RunInfo> {
        self.runs.iter().rev().find(|r| !r.done && !r.bark)
    }

    /// Picks option `index` (from 1) in conversation `id`.
    pub fn choose(&mut self, id: u64, index: usize) {
        self.picks.insert(id, index);
    }

    /// Picks option `index`, its check (if it has one) passing or failing as `pass` says.
    pub fn choose_forced(&mut self, id: u64, index: usize, pass: Option<bool>) {
        self.picks.insert(id, index);
        match pass {
            Some(p) => self.forced.insert(id, p),
            None => self.forced.remove(&id),
        };
    }
}

// ---------------------------------------------------------------------------------- barks

/// A bark line being said: a speech bubble over its speaker for a few seconds.
#[derive(Clone, Debug, Serialize)]
pub struct BarkLine {
    /// The bark's run (`StoryRuns`).
    pub run: u64,
    pub speaker: String,
    #[serde(skip)]
    pub entity: Option<Entity>,
    pub text: String,
    /// Real seconds it has been up, and how long it stays.
    pub age: f32,
    pub secs: f32,
    #[serde(skip)]
    marker: Option<Entity>,
}

/// The barks being said now (the UI's world markers show them in the game, the editor draws
/// them in its view).
#[derive(Resource, Default)]
pub struct StoryBarks {
    pub lines: Vec<BarkLine>,
    /// Changes whenever a line comes or goes.
    pub version: u64,
}

/// The entity a line's speaker names: one of `owner`'s descendants of that name, else the
/// first in the world.
fn speaker_entity(world: &mut World, name: &str, owner: Option<Entity>) -> Option<Entity> {
    if let Some(o) = owner {
        let mut stack = vec![o];
        while let Some(e) = stack.pop() {
            if world.get::<Name>(e).map(|n| n.as_str()) == Some(name) {
                return Some(e);
            }
            if let Some(ch) = world.get::<Children>(e) {
                stack.extend(ch.iter());
            }
        }
    }
    cast(world, name)
}

/// `speaker` says `text` for `secs` real seconds, over their head (over `owner` when no one
/// has that name); a line they were still saying goes.
pub fn bark_say(
    world: &mut World,
    run: u64,
    speaker: &str,
    text: &str,
    secs: f32,
    owner: Option<Entity>,
) {
    let entity = speaker_entity(world, speaker, owner).or(owner);
    let gone: Vec<Option<Entity>> = {
        let mut barks = world.get_resource_or_insert_with(StoryBarks::default);
        let mut gone = Vec::new();
        barks.lines.retain(|l| {
            let same = l.entity.is_some() && l.entity == entity || l.speaker == speaker;
            if same {
                gone.push(l.marker);
            }
            !same
        });
        gone
    };
    for m in gone.into_iter().flatten() {
        if let Ok(e) = world.get_entity_mut(m) {
            e.despawn();
        }
    }
    let at = entity.and_then(|e| crate::cutscene::world_pose(world, e).map(|t| t.translation));
    let has_markers = world
        .get_resource::<engine_core::registry::ApiRegistry>()
        .is_some_and(|r| r.get("hud.marker").is_some());
    let marker = match at {
        Some(p) if has_markers => call_api(
            world,
            "hud.marker",
            json!({
                "title": speaker,
                "subtitle": text,
                "icon": "dot",
                "color": "#ece6d6",
                "position": [p.x, p.y + 2.05, p.z],
                "distance": false,
                "always": true,
            }),
        )
        .ok()
        .and_then(|out| out["entity"].as_u64())
        .and_then(Entity::try_from_bits),
        _ => None,
    };
    let mut barks = world.get_resource_or_insert_with(StoryBarks::default);
    barks.lines.push(BarkLine {
        run,
        speaker: speaker.to_string(),
        entity,
        text: text.to_string(),
        age: 0.0,
        secs: secs.max(0.5),
        marker,
    });
    barks.version += 1;
}

/// `__story_speak(run, speaker, text, kind, tags, line_id, secs, owner)`.
type SpeakArgs = (
    u64,
    Option<String>,
    String,
    String,
    Option<Vec<String>>,
    String,
    f32,
    mlua::Value,
);

/// Moods a line's Yarn tags can carry (engine_world's speech contract).
pub(crate) const MOODS: [&str; 8] = [
    "angry", "afraid", "sad", "happy", "pained", "whisper", "shout", "scared",
];

/// Tells everyone who shows or voices lines that `speaker` says `text` now (engine_world
/// `SpokenLine`: Animation moves the face, Audio voices it and writes subtitles). `kind` is
/// `conversation`, `bark`, `narration` or `shout`; a `#shout` tag makes any line a shout.
/// Nothing happens in a world without the speech contract.
#[allow(clippy::too_many_arguments)]
pub fn speak(
    world: &mut World,
    run: u64,
    speaker: &str,
    text: &str,
    kind: &str,
    tags: &[String],
    line_id: &str,
    secs: f32,
    owner: Option<Entity>,
) {
    use engine_world::{LineKind, SpokenLine};
    if !world.contains_resource::<bevy_ecs::message::Messages<SpokenLine>>() {
        return;
    }
    let mood = tags
        .iter()
        .find(|t| MOODS.contains(&t.as_str()))
        .cloned()
        .unwrap_or_default();
    let kind = match kind {
        _ if mood == "shout" => LineKind::Shout,
        "bark" => LineKind::Bark,
        "narration" => LineKind::Narration,
        "shout" => LineKind::Shout,
        _ => LineKind::Conversation,
    };
    let me = crate::quest_world::player(world);
    let entity = if speaker.is_empty() {
        None
    } else if speaker.eq_ignore_ascii_case("player") || speaker == "You" {
        me
    } else {
        speaker_entity(world, speaker, owner).or(owner)
    };
    let kind = if entity.is_none() && speaker.is_empty() {
        LineKind::Narration
    } else {
        kind
    };
    // Said to the player, or (the player's own line) to whoever they talk with.
    let to = if entity.is_some() && entity == me {
        owner
    } else if kind == LineKind::Bark {
        None
    } else {
        me
    };
    world.write_message(SpokenLine {
        speaker: entity,
        speaker_name: crate::translate::name(world, speaker),
        line_id: line_id.to_string(),
        text: text.to_string(),
        kind,
        to,
        mood,
        secs: secs.max(0.0),
        run,
    });
}

/// Lines whose time is up go (every frame, real time).
fn age_barks(world: &mut World) {
    let dt = world
        .get_resource::<engine_core::prelude::Time>()
        .map(|t| t.real_delta_secs())
        .unwrap_or(1.0 / 60.0)
        .min(0.1);
    let Some(mut barks) = world.get_resource_mut::<StoryBarks>() else {
        return;
    };
    if barks.lines.is_empty() {
        return;
    }
    let mut gone = Vec::new();
    barks.lines.retain_mut(|l| {
        l.age += dt;
        let keep = l.age < l.secs;
        if !keep {
            gone.push(l.marker);
        }
        keep
    });
    if !gone.is_empty() {
        barks.version += 1;
    }
    for m in gone.into_iter().flatten() {
        if let Ok(e) = world.get_entity_mut(m) {
            e.despawn();
        }
    }
}

/// Every bark goes at once (the editor's Stop, scripts held).
pub fn clear_barks(world: &mut World) {
    let Some(mut barks) = world.get_resource_mut::<StoryBarks>() else {
        return;
    };
    if barks.lines.is_empty() {
        return;
    }
    let all = std::mem::take(&mut barks.lines);
    barks.version += 1;
    for m in all.into_iter().filter_map(|l| l.marker) {
        if let Ok(e) = world.get_entity_mut(m) {
            e.despawn();
        }
    }
}

// ------------------------------------------------------------------------- the runtime

fn json_to_lua(lua: &mlua::Lua, v: &Json) -> mlua::Result<mlua::Value> {
    crate::convert::to_lua(lua, v)
}

/// The Luau side's helpers (`__story_*`, `__facts`, `__quest_*`), hidden after the preludes
/// load.
pub(crate) fn install(lua: &mlua::Lua) -> mlua::Result<()> {
    use crate::access::{read_world_as, shared, with_world_as};
    use mlua::{Table, Value};
    let g = lua.globals();
    crate::scenes::install(lua)?;

    // facts: a table whose reads and writes go to StoryFacts.
    let facts = lua.create_table()?;
    let meta = lua.create_table()?;
    meta.set(
        "__index",
        lua.create_function(|lua, (_, k): (Table, String)| {
            let v = read_world_as(lua, "facts", |w| {
                Ok(w.get_resource::<StoryFacts>()
                    .and_then(|f| f.get(&k).cloned()))
            })?;
            match v {
                Some(v) => json_to_lua(lua, &v),
                None => Ok(Value::Nil),
            }
        })?,
    )?;
    meta.set(
        "__newindex",
        lua.create_function(|lua, (_, k, v): (Table, String, Value)| {
            let j = crate::convert::to_json(&v)?;
            with_world_as(lua, "facts", |w| {
                w.get_resource_or_insert_with(StoryFacts::default)
                    .set(&k, j);
                Ok(())
            })
        })?,
    )?;
    meta.set(
        "__iter",
        lua.create_function(|lua, _: Table| {
            let all = read_world_as(lua, "facts", |w| {
                Ok(w.get_resource::<StoryFacts>()
                    .map(|f| f.values.clone())
                    .unwrap_or_default())
            })?;
            let t = lua.create_table()?;
            for (k, v) in all {
                t.set(k, json_to_lua(lua, &v)?)?;
            }
            let next: mlua::Function = lua.globals().get("next")?;
            Ok((next, t))
        })?,
    )?;
    facts.set_metatable(Some(meta))?;
    g.set("facts", facts)?;

    g.set(
        "__story_module",
        lua.create_function(|lua, path: String| {
            let root = read_world_as(lua, "dialogue", |w| Ok(crate::scripts_root(w)))?;
            let (src, version, problems, declares, name) = with_world_as(lua, "dialogue", |w| {
                let mut files = w.get_resource_or_insert_with(DialogueFiles::default);
                let f = files.get(&root, &path).map_err(mlua::Error::runtime)?;
                Ok((
                    f.compiled.luau.clone(),
                    f.version,
                    f.compiled.problems.clone(),
                    f.compiled.declares.clone(),
                    normalize_yarn(&path),
                ))
            })?;
            if let Some(p) = problems.first() {
                return Err(mlua::Error::runtime(format!(
                    "{name}:{}: {}{}",
                    p.line,
                    p.message,
                    if problems.len() > 1 {
                        format!(" (and {} more)", problems.len() - 1)
                    } else {
                        String::new()
                    }
                )));
            }
            with_world_as(lua, "dialogue", |w| {
                let mut facts = w.get_resource_or_insert_with(StoryFacts::default);
                for (k, v) in declares {
                    facts.default_to(&k, v);
                }
                Ok(())
            })?;
            let module: Table = lua.load(&src).set_name(format!("@{name}")).eval()?;
            Ok((module, version, name))
        })?,
    )?;
    g.set(
        "__story_version",
        lua.create_function(|lua, path: String| {
            let root = read_world_as(lua, "dialogue", |w| Ok(crate::scripts_root(w)))?;
            with_world_as(lua, "dialogue", |w| {
                let mut files = w.get_resource_or_insert_with(DialogueFiles::default);
                Ok(files.get(&root, &path).map(|f| f.version).unwrap_or(0))
            })
        })?,
    )?;
    g.set(
        "__story_visit",
        lua.create_function(|lua, (title, add): (String, bool)| {
            with_world_as(lua, "visited", |w| {
                let mut f = w.get_resource_or_insert_with(StoryFacts::default);
                if add {
                    *f.visits.entry(title.clone()).or_default() += 1;
                    f.version += 1;
                }
                Ok(f.visits.get(&title).copied().unwrap_or(0))
            })
        })?,
    )?;
    g.set(
        "__story_once",
        lua.create_function(|lua, (key, mark): (String, bool)| {
            with_world_as(lua, "once", |w| {
                let mut f = w.get_resource_or_insert_with(StoryFacts::default);
                let seen = f.once.contains(&key);
                if mark && !seen {
                    f.once.push(key);
                    f.version += 1;
                }
                Ok(seen)
            })
        })?,
    )?;
    g.set(
        "__story_owner",
        lua.create_function(|lua, ()| {
            let owner = shared(lua).owner;
            match owner {
                Some(e) => lua
                    .create_userdata(crate::entity::EntityRef(e))
                    .map(Value::UserData),
                None => Ok(Value::Nil),
            }
        })?,
    )?;
    g.set(
        "__story_set_owner",
        lua.create_function(|lua, owner: Value| {
            let e = match &owner {
                Value::UserData(ud) => ud.borrow::<crate::entity::EntityRef>().ok().map(|e| e.0),
                _ => None,
            };
            shared(lua).owner = e;
            Ok(())
        })?,
    )?;
    g.set(
        "__story_new_id",
        lua.create_function(|lua, ()| {
            with_world_as(lua, "dialogue", |w| {
                let mut runs = w.get_resource_or_insert_with(StoryRuns::default);
                runs.next_id += 1;
                Ok(runs.next_id)
            })
        })?,
    )?;
    g.set(
        "__story_has_api",
        lua.create_function(|lua, name: String| {
            read_world_as(lua, "dialogue", |w| {
                Ok(w.get_resource::<engine_core::registry::ApiRegistry>()
                    .is_some_and(|r| r.get(&name).is_some()))
            })
        })?,
    )?;
    g.set(
        "__story_error",
        lua.create_function(|lua, (path, message): (String, String)| {
            let owner = shared(lua).owner;
            crate::access::push_error(lua, Some(&path), owner, &message);
            Ok(())
        })?,
    )?;
    g.set(
        "__story_report",
        lua.create_function(|lua, (id, info): (u64, Table)| {
            let j = crate::convert::to_json(&Value::Table(info))?;
            with_world_as(lua, "dialogue", |w| {
                let mut runs = w.get_resource_or_insert_with(StoryRuns::default);
                let mut r: RunInfo = serde_json::from_value(j).unwrap_or_else(|e| {
                    engine_core::log::warn!("story: conversation {id}'s report: {e}");
                    RunInfo::default()
                });
                r.id = id;
                match runs.runs.iter_mut().find(|x| x.id == id) {
                    Some(x) => *x = r,
                    None => {
                        runs.runs.push(r);
                        // Keep the last few finished ones for the editor.
                        let done = runs.runs.iter().filter(|x| x.done).count();
                        if done > 8
                            && let Some(i) = runs.runs.iter().position(|x| x.done)
                        {
                            runs.runs.remove(i);
                        }
                    }
                }
                runs.version += 1;
                Ok(())
            })
        })?,
    )?;
    g.set(
        "__story_take",
        lua.create_function(|lua, id: u64| {
            with_world_as(lua, "dialogue", |w| {
                let mut runs = w.get_resource_or_insert_with(StoryRuns::default);
                let stop = runs.stops.contains(&id);
                runs.stops.retain(|s| *s != id);
                let pick = runs.picks.remove(&id);
                let forced = if pick.is_some() {
                    runs.forced.remove(&id)
                } else {
                    None
                };
                Ok((pick, stop, forced))
            })
        })?,
    )?;
    g.set(
        "__story_check_get",
        lua.create_function(|lua, key: String| {
            let v = read_world_as(lua, "dialogue", |w| {
                Ok(w.get_resource::<StoryFacts>()
                    .and_then(|f| f.checks.get(&key).cloned()))
            })?;
            match v {
                Some(v) => json_to_lua(lua, &v),
                None => Ok(Value::Nil),
            }
        })?,
    )?;
    g.set(
        "__story_check_set",
        lua.create_function(|lua, (key, v): (String, Value)| {
            let j = crate::convert::to_json(&v)?;
            with_world_as(lua, "dialogue", |w| {
                let mut f = w.get_resource_or_insert_with(StoryFacts::default);
                if j.is_null() {
                    f.checks.remove(&key);
                } else {
                    f.checks.insert(key, j);
                }
                f.version += 1;
                Ok(())
            })
        })?,
    )?;
    g.set(
        "__story_luck",
        lua.create_function(|lua, op: String| {
            with_world_as(lua, "dialogue", |w| {
                let mut f = w.get_resource_or_insert_with(StoryFacts::default);
                match op.as_str() {
                    "fail" => f.luck += 1,
                    "pass" => f.luck = 0,
                    _ => return Ok(f.luck),
                }
                f.version += 1;
                Ok(f.luck)
            })
        })?,
    )?;
    g.set(
        "__story_settings",
        lua.create_function(|lua, ()| {
            let st = read_world_as(lua, "dialogue", |w| {
                Ok(w.get_resource::<StorySettings>()
                    .cloned()
                    .unwrap_or_default())
            })?;
            let t = lua.create_table()?;
            t.set("dice", st.dice.clone())?;
            t.set("difficulty", st.difficulty.clone())?;
            t.set("luck", st.luck)?;
            t.set("shift", st.shift())?;
            Ok(t)
        })?,
    )?;
    g.set(
        "__story_settings_set",
        lua.create_function(|lua, t: Table| {
            let j = crate::convert::to_json(&Value::Table(t))?;
            with_world_as(lua, "dialogue", |w| {
                apply_settings(w, &j)
                    .map(|_| ())
                    .map_err(mlua::Error::runtime)
            })
        })?,
    )?;
    g.set(
        "__story_real_dt",
        lua.create_function(|lua, ()| {
            read_world_as(lua, "dialogue", |w| {
                // A hurried live run hurries lines said too (not the world's slow motion).
                let pace = w.get_resource::<StoryPace>().map_or(1.0, |p| p.0);
                Ok(w.get_resource::<engine_core::prelude::Time>()
                    .map(|t| t.real_delta_secs() as f64)
                    .unwrap_or(1.0 / 60.0)
                    .min(0.1)
                    * pace)
            })
        })?,
    )?;
    g.set(
        "__story_bark_say",
        lua.create_function(
            |lua, (run, speaker, text, secs, owner): (u64, String, String, f32, Value)| {
                let owner = match &owner {
                    Value::UserData(ud) => {
                        ud.borrow::<crate::entity::EntityRef>().ok().map(|e| e.0)
                    }
                    _ => None,
                };
                with_world_as(lua, "dialogue", |w| {
                    bark_say(w, run, &speaker, &text, secs, owner);
                    Ok(())
                })
            },
        )?,
    )?;
    g.set(
        "__story_tr",
        lua.create_function(
            |lua, (id, src, vals): (String, String, Option<Vec<String>>)| {
                with_world_as(lua, "dialogue", |w| {
                    Ok(crate::translate::say(
                        w,
                        &id,
                        &src,
                        &vals.unwrap_or_default(),
                    ))
                })
            },
        )?,
    )?;
    g.set(
        "__story_name",
        lua.create_function(|lua, name: String| {
            read_world_as(lua, "dialogue", |w| Ok(crate::translate::name(w, &name)))
        })?,
    )?;
    g.set(
        "__story_speak",
        lua.create_function(
            |lua, (run, speaker, text, kind, tags, line_id, secs, owner): SpeakArgs| {
                let owner = match &owner {
                    Value::UserData(ud) => {
                        ud.borrow::<crate::entity::EntityRef>().ok().map(|e| e.0)
                    }
                    _ => None,
                };
                with_world_as(lua, "dialogue", |w| {
                    speak(
                        w,
                        run,
                        speaker.as_deref().unwrap_or(""),
                        &text,
                        &kind,
                        &tags.unwrap_or_default(),
                        &line_id,
                        secs,
                        owner,
                    );
                    Ok(())
                })
            },
        )?,
    )?;
    g.set(
        "__story_dt",
        lua.create_function(|lua, ()| {
            read_world_as(lua, "dialogue", |w| {
                let pace = w.get_resource::<StoryPace>().map_or(1.0, |p| p.0);
                Ok(w.get_resource::<engine_core::prelude::Time>()
                    .map(|t| t.delta_secs() as f64)
                    .unwrap_or(1.0 / 60.0)
                    * pace)
            })
        })?,
    )?;
    g.set(
        "__quest_module",
        lua.create_function(|lua, have: u64| {
            let (src, version) = read_world_as(lua, "quests", |w| {
                Ok(w.get_resource::<QuestBook>()
                    .map(|q| (q.luau.clone(), q.version))
                    .unwrap_or_default())
            })?;
            if version == have || src.is_empty() {
                return Ok((Value::Nil, version));
            }
            let t: Table = lua.load(&src).set_name("@quests").eval()?;
            Ok((Value::Table(t), version))
        })?,
    )?;
    g.set(
        "__quest_ctl",
        lua.create_function(|lua, (what, id, arg): (String, String, Option<String>)| {
            with_world_as(lua, "quests", |w| {
                let root = crate::scripts_root(w);
                if let Some(mut book) = w.get_resource_mut::<QuestBook>() {
                    book.reload(&root);
                }
                let state = |w: &World| {
                    w.get_resource::<QuestBook>()
                        .map(|b| b.state(&id).name().to_string())
                        .unwrap_or_default()
                };
                match what.as_str() {
                    "start" => {
                        start_quest(w, &id, None).map_err(mlua::Error::runtime)?;
                        return Ok(state(w));
                    }
                    "set_stage" => {
                        set_stage_now(w, &id, arg.as_deref().unwrap_or_default())
                            .map_err(mlua::Error::runtime)?;
                        return Ok(state(w));
                    }
                    "role" | "role_text" => {
                        let r = arg.as_deref().unwrap_or_default();
                        let f = w
                            .get_resource::<QuestBook>()
                            .and_then(|b| b.runs.get(&id)?.roles.get(r).cloned());
                        return Ok(f
                            .map(|f| if what == "role" { f.name } else { f.text })
                            .unwrap_or_default());
                    }
                    _ => {}
                }
                let mut facts = w.remove_resource::<StoryFacts>().unwrap_or_default();
                let out = match w.get_resource_mut::<QuestBook>() {
                    Some(mut book) => match what.as_str() {
                        "complete" | "fail" => {
                            book.finish(&mut facts, &id, what == "fail");
                            Ok(book.state(&id).name().to_string())
                        }
                        "stage" => Ok(book
                            .runs
                            .get(&id)
                            .and_then(|r| r.active.last().cloned())
                            .unwrap_or_default()),
                        "reached" => Ok(book
                            .runs
                            .get(&id)
                            .is_some_and(|r| r.reached(arg.as_deref().unwrap_or_default()))
                            .to_string()),
                        _ => Ok(book.state(&id).name().to_string()),
                    },
                    None => Err("there are no quests".to_string()),
                };
                w.insert_resource(facts);
                out.map_err(mlua::Error::runtime)
            })
        })?,
    )?;
    g.set(
        "__story_near",
        lua.create_function(|lua, (name, meters): (String, f64)| {
            with_world_as(lua, "quests", |w| Ok(player_near(w, &name, meters)))
        })?,
    )?;
    g.set(
        "__story_event",
        lua.create_function(|lua, ev: Value| {
            let j = crate::convert::to_json(&ev)?;
            let ev = crate::quest_world::StoryEvent::from_json(&j).map_err(mlua::Error::runtime)?;
            with_world_as(lua, "quests", |w| {
                crate::quest_world::push_event(w, ev);
                Ok(())
            })
        })?,
    )?;
    // What conversations and conditions ask of the world: "files" (a folder's .yarn files),
    // "has" / "field" / "tag" (an entity's registered components, a field of one, its Talk
    // tags), "visited" / "inside" (places), "hours" (the story clock).
    g.set(
        "__story_info",
        lua.create_function(|lua, (what, a, b): (String, Value, Option<String>)| {
            let ent = match &a {
                Value::UserData(ud) => ud.borrow::<crate::entity::EntityRef>().ok().map(|e| e.0),
                _ => None,
            };
            let text = match &a {
                Value::String(s) => s.to_str().map(|s| s.to_string()).unwrap_or_default(),
                _ => String::new(),
            };
            let out: Json = with_world_as(lua, "quests", |w| {
                Ok(match what.as_str() {
                    "files" => {
                        let root = crate::scripts_root(w);
                        json!(find_files(&root, &text, "yarn"))
                    }
                    "has" => {
                        let comp = b.clone().unwrap_or_default();
                        json!(ent.is_some_and(|e| crate::quest_world::entity_with(
                            w,
                            e,
                            &comp,
                            &Json::Null
                        )))
                    }
                    "tag" => {
                        let tag = b.clone().unwrap_or_default();
                        json!(ent.is_some_and(|e| {
                            w.get::<crate::quest_world::Talk>(e)
                                .is_some_and(|t| t.tags.contains(&tag))
                        }))
                    }
                    "field" => {
                        let path = b.clone().unwrap_or_default();
                        let (comp, field) = path.split_once('.').unwrap_or((path.as_str(), ""));
                        let value = ent.and_then(|e| {
                            let reg = w.get_resource::<engine_core::registry::TypeRegistry>()?;
                            let entry = reg.component(comp)?;
                            (entry.get)(w, e)
                        });
                        let mut v = value.unwrap_or(Json::Null);
                        for k in field.split('.').filter(|k| !k.is_empty()) {
                            v = v.get(k).cloned().unwrap_or(Json::Null);
                        }
                        v
                    }
                    "visited" => json!(
                        w.get_resource::<crate::quest_world::StoryWorld>()
                            .is_some_and(|s| s.visited.contains_key(&text))
                    ),
                    "inside" => json!(
                        w.get_resource::<crate::quest_world::StoryWorld>()
                            .is_some_and(|s| s.inside.contains(&text))
                    ),
                    "hours" => json!(crate::quest_world::game_hours(w)),
                    "hour" => json!(crate::quest_world::game_hours(w).rem_euclid(24.0)),
                    "happened" => {
                        let who = b.clone().unwrap_or_default();
                        json!(
                            w.get_resource::<crate::quest_world::StoryWorld>()
                                .is_some_and(|s| crate::quest_world::has_happened(s, &text, &who))
                        )
                    }
                    "dead" | "count_dead" => {
                        let n = w
                            .get_resource::<crate::quest_world::StoryWorld>()
                            .map_or(0, |s| {
                                s.dead
                                    .iter()
                                    .filter(|d| crate::quest_world::glob(&text, d))
                                    .count()
                            });
                        if what == "dead" {
                            json!(n > 0)
                        } else {
                            json!(n)
                        }
                    }
                    "alive" | "count_alive" => {
                        let dead = w
                            .get_resource::<crate::quest_world::StoryWorld>()
                            .map(|s| s.dead.clone())
                            .unwrap_or_default();
                        let n = w
                            .query::<&engine_core::prelude::Name>()
                            .iter(w)
                            .filter(|n| {
                                crate::quest_world::glob(&text, n.as_str())
                                    && !dead.contains(n.as_str())
                            })
                            .count();
                        if what == "alive" {
                            json!(n > 0)
                        } else {
                            json!(n)
                        }
                    }
                    "at_place" => {
                        let place = b.clone().unwrap_or_default();
                        json!(crate::quest_world::at_place(w, &text, &place))
                    }
                    // The law (bounty.rs): story_info("law", owner, "bounty").
                    "law" => crate::bounty::info(w, b.as_deref().unwrap_or_default(), ent),
                    // Bouts (bout.rs): story_info("bout", id, "won").
                    "bout" => crate::bout::info(w, b.as_deref().unwrap_or_default(), &text),
                    // The player's disguise (disguise.rs): story_info("disguise", owner, "on").
                    "disguise" => crate::disguise::info(w, b.as_deref().unwrap_or_default(), ent),
                    // Cases (case.rs): story_info("case", owner or name, "names").
                    "case" => crate::case::info(w, b.as_deref().unwrap_or_default(), ent, &text),
                    // Words going round (rumour.rs): story_info("rumour", owner or word id,
                    // "says").
                    "rumour" => {
                        crate::rumour::info(w, b.as_deref().unwrap_or_default(), ent, &text)
                    }
                    // Clearing a name (purge.rs): story_info("purge", owner or id, what).
                    "purge" => crate::purge::info(w, b.as_deref().unwrap_or_default(), ent, &text),
                    // Companions' talk (companion.rs): story_info("companion", owner, what).
                    "companion" => {
                        crate::companion::info(w, b.as_deref().unwrap_or_default(), ent, &text)
                    }
                    // On the road (road.rs): story_info("road", owner or id, what).
                    "road" => crate::road::info(w, b.as_deref().unwrap_or_default(), ent, &text),
                    "fair" => crate::fair::info(w, b.as_deref().unwrap_or_default(), ent, &text),
                    "guild" => crate::guild::info(w, b.as_deref().unwrap_or_default(), ent, &text),
                    // The reeve's chase (chase.rs): story_info("chase", owner, what).
                    "chase" => crate::chase::info(w, b.as_deref().unwrap_or_default(), ent, &text),
                    // Strangers (stranger.rs): story_info("stranger", owner, what).
                    "stranger" => {
                        crate::stranger::info(w, b.as_deref().unwrap_or_default(), ent, &text)
                    }
                    // The toll book (warrant.rs): story_info("warrant", owner, what).
                    "warrant" => {
                        crate::warrant::info(w, b.as_deref().unwrap_or_default(), ent, &text)
                    }
                    // Fish days (fish.rs): story_info("fish", owner, what).
                    "fish" => crate::fish::info(w, b.as_deref().unwrap_or_default(), ent, &text),
                    // Bones at the inns' tables (bones.rs): story_info("bones", owner, what).
                    "bones" => crate::bones::info(w, b.as_deref().unwrap_or_default(), ent, &text),
                    // The healer's hands and the beast (sick.rs): story_info("sick", owner, what).
                    "sick" => crate::sick::info(w, b.as_deref().unwrap_or_default(), ent, &text),
                    // Wounds before the reeve, wear at the anvil (wounds.rs).
                    "wounds" => {
                        crate::wounds::info(w, b.as_deref().unwrap_or_default(), ent, &text)
                    }
                    // Armed in the market, notices, the view of arms (arms.rs).
                    "arms" => crate::arms::info(w, b.as_deref().unwrap_or_default(), ent, &text),
                    // Titles the Valley gives: the tithing, the ale-taster (offices.rs).
                    "offices" => {
                        crate::offices::info(w, b.as_deref().unwrap_or_default(), ent, &text)
                    }
                    // After the bell: the curfew, the taverns, the eaves (curfew.rs).
                    "curfew" => {
                        crate::curfew::info(w, b.as_deref().unwrap_or_default(), ent, &text)
                    }
                    // The lights on the barrow: the hill-digger hunted (necromancer.rs).
                    "necromancer" => {
                        crate::necromancer::info(w, b.as_deref().unwrap_or_default(), ent, &text)
                    }
                    // The dead who walk: the revenant laid or burned (revenant.rs).
                    "revenant" => {
                        crate::revenant::info(w, b.as_deref().unwrap_or_default(), ent, &text)
                    }
                    // The constable's staff: the watch, the stocks, the hue (constable.rs).
                    "constable" => {
                        crate::constable::info(w, b.as_deref().unwrap_or_default(), ent, &text)
                    }
                    // The shrine ale: the gathering, the King, the games (shrine_ale.rs).
                    "shrine_ale" => {
                        crate::shrine_ale::info(w, b.as_deref().unwrap_or_default(), ent, &text)
                    }
                    // Beating the bounds: the walk, the stone, the hedge, the ford (bounds.rs).
                    "bounds" => {
                        crate::bounds::info(w, b.as_deref().unwrap_or_default(), ent, &text)
                    }
                    // The harvest: the boon, the tithe, the neck, the gleaning (harvest.rs).
                    "harvest" => {
                        crate::harvest::info(w, b.as_deref().unwrap_or_default(), ent, &text)
                    }
                    // Michaelmas: the account, the choosing, the fair (michaelmas.rs).
                    "michaelmas" => {
                        crate::michaelmas::info(w, b.as_deref().unwrap_or_default(), ent, &text)
                    }
                    // Martinmas: the pannage, rent day, the slaughter (martinmas.rs).
                    "martinmas" => {
                        crate::martinmas::info(w, b.as_deref().unwrap_or_default(), ent, &text)
                    }
                    // Christmas: the Yule log, the hens, the dinner, the plough (christmas.rs).
                    "christmas" => {
                        crate::christmas::info(w, b.as_deref().unwrap_or_default(), ent, &text)
                    }
                    // Candlemas: the candles, the meadow, the gap, the fold (candlemas.rs).
                    "candlemas" => {
                        crate::candlemas::info(w, b.as_deref().unwrap_or_default(), ent, &text)
                    }
                    // Lady Day and Easter: the sowing, the harrow, the rooks, the eggs
                    // (lady_day.rs).
                    "lady_day" => {
                        crate::lady_day::info(w, b.as_deref().unwrap_or_default(), ent, &text)
                    }
                    // What someone thinks of the player (standing.rs): story_info("regard",
                    // owner or name, "tier").
                    "regard" => {
                        crate::standing::info(w, b.as_deref().unwrap_or_default(), ent, &text)
                    }
                    _ => Json::Null,
                })
            })?;
            json_to_lua(lua, &out)
        })?,
    )?;
    Ok(())
}

/// Runs the conversations one frame and ticks the quests (after the scripts).
pub(crate) fn run_story(world: &mut World) {
    if world.contains_resource::<crate::ScriptsHeld>() {
        clear_barks(world);
        clear_markers(world);
        return;
    }
    age_barks(world);
    let now = world
        .get_resource::<engine_core::prelude::Time>()
        .map(|t| t.elapsed_secs() as f64)
        .unwrap_or(0.0);
    // The mods' story folders over the game's, from the load order ([`crate::mods`]).
    crate::mods::refresh(world, now, false);
    let root = crate::scripts_root(world);
    if let Some(mut book) = world.get_resource_mut::<QuestBook>()
        && (now - book.checked >= 0.5 || book.version == 0)
    {
        book.checked = now;
        book.reload(&root);
    }
    crate::translate::step(world, now);
    let map = world
        .get_resource::<StorySettings>()
        .is_some_and(|s| s.map.is_some());
    if let Some(mut book) = world.get_resource_mut::<QuestBook>() {
        book.map_points = map;
        book.refresh_repeats();
    }
    crate::quest_world::advance_clock(world);
    // The law hears of a robbery before a quest it starts asks after it.
    crate::bounty::robbed::hear(world);
    // So is what the player wears (and who saw through it).
    crate::disguise::step(world);
    // And the cases: crimes nobody saw clearly, and who is held for them.
    crate::case::step(world);
    // And what people say of it all, passed on each quarter hour.
    crate::rumour::step(world);
    crate::purge::step(world);
    crate::companion::step(world);
    // The road: after the robbery is heard, so a letter or a road sold finds it.
    crate::road::step(world);
    crate::fair::step(world);
    crate::guild::step(world);
    crate::chase::step(world);
    crate::stranger::step(world);
    crate::warrant::step(world);
    crate::fish::step(world);
    crate::bones::step(world);
    crate::sick::step(world);
    crate::wounds::step(world);
    crate::arms::step(world);
    crate::offices::step(world);
    crate::curfew::step(world);
    crate::necromancer::step(world);
    crate::revenant::step(world);
    crate::constable::step(world);
    crate::shrine_ale::step(world);
    crate::bounds::step(world);
    crate::harvest::step(world);
    crate::michaelmas::step(world);
    crate::martinmas::step(world);
    crate::christmas::step(world);
    crate::candlemas::step(world);
    crate::lady_day::step(world);
    crate::quest_world::gather(world);
    handle_events(world);
    tick(world, false);
    // What the quests did (ended, ...) is handled next frame, as Skyrim's events are.
    let out = world
        .get_resource_mut::<QuestBook>()
        .map(|mut b| std::mem::take(&mut b.events_out))
        .unwrap_or_default();
    if !out.is_empty() {
        let mut sw = world.get_resource_or_insert_with(crate::quest_world::StoryWorld::default);
        for e in out {
            let h = e.at;
            sw.push(e, h);
        }
    }
    crate::quest_do::run_actions(world, false);
    // The referee watches the bout a stage's row (or a conversation) started.
    crate::bout::step(world);
    crate::quest_do::keep_standing(world);
    crate::quest_do::step_delayed(world);
    crate::quest_sight::step(world);
    crate::bounty::step(world);
    crate::scenes::step_walks(world);
    crate::live::step(world);
    crate::report::step(world);
    crate::film::step(world);
    crate::sweep::step(world);
    send_to_journal(world);
    sync_markers(world);
}

/// Starts quest `id`, filling its roles from the world (and `event`, when an event starts it):
/// Err says which role nothing fits. Does nothing to a quest already going or over.
pub fn start_quest(world: &mut World, id: &str, event: Option<&StoryEvent>) -> Result<(), String> {
    let root = crate::scripts_root(world);
    let def = {
        let mut book = world.get_resource_or_insert_with(QuestBook::default);
        if book.version == 0 {
            book.reload(&root);
        }
        book.def(id)
            .cloned()
            .ok_or_else(|| format!("there is no quest '{id}' (quests/{id}.quest)"))?
    };
    if !world.resource::<QuestBook>().can_start(id) {
        return Ok(());
    }
    let roles = crate::quest_world::fill_roles(world, &def, event)?;
    let mut facts = world.remove_resource::<StoryFacts>().unwrap_or_default();
    let out = world
        .resource_mut::<QuestBook>()
        .start_with(&mut facts, id, roles);
    world.insert_resource(facts);
    out
}

/// Puts quest `id` in `stage` by hand, starting it first (its roles filled) if it isn't going.
pub fn set_stage_now(world: &mut World, id: &str, stage: &str) -> Result<(), String> {
    let active = world
        .get_resource::<QuestBook>()
        .is_some_and(|b| b.state(id) == QuestState::Active);
    if !active {
        if let Some(mut b) = world.get_resource_mut::<QuestBook>() {
            b.runs.remove(id);
        }
        start_quest(world, id, None)?;
    }
    let mut facts = world.remove_resource::<StoryFacts>().unwrap_or_default();
    let out = world
        .get_resource_mut::<QuestBook>()
        .map(|mut b| b.set_stage(&mut facts, id, stage))
        .unwrap_or_else(|| Err("there are no quests".into()));
    world.insert_resource(facts);
    out
}

/// The story events waiting: each counts the objectives whose `on` it matches and starts the
/// quests whose `start_on` it matches (one per pool), as Skyrim's Story Manager does.
pub(crate) fn handle_events(world: &mut World) {
    let events = crate::quest_world::take_events(world);
    for ev in events {
        handle_event(world, &ev);
    }
}

/// The quests an event of `kind` could start or count.
fn event_candidates(book: &QuestBook, kind: &str) -> (Vec<String>, Vec<String>) {
    let mut start = Vec::new();
    let mut count = Vec::new();
    for d in &book.defs {
        if d.start_on.as_ref().is_some_and(|m| m.event == kind) && book.can_start(&d.id) {
            start.push(d.id.clone());
        }
        if book.state(&d.id) == QuestState::Active
            && d.all_objectives()
                .iter()
                .any(|o| o.on.as_ref().is_some_and(|m| m.event == kind))
        {
            count.push(d.id.clone());
        }
    }
    (start, count)
}

pub fn handle_event(world: &mut World, ev: &StoryEvent) {
    let (start, count) = match world.get_resource::<QuestBook>() {
        Some(b) => event_candidates(b, &ev.kind),
        None => return,
    };
    if start.is_empty() && count.is_empty() {
        return;
    }
    let mut ids = start.clone();
    ids.extend(count.iter().cloned());
    let ev_json = json!(ev);
    let out = crate::with_runtime(world, |world, rt, _| {
        let _lent = crate::access::lend_world(&rt.lua, world);
        let f: mlua::Function = rt.lua.named_registry_value(EVENT)?;
        let e = json_to_lua(&rt.lua, &ev_json)?;
        let list = rt.lua.create_sequence_from(ids.iter().cloned())?;
        let r: mlua::Value = f.call((e, list))?;
        crate::convert::to_json(&r)
    });
    let out = match out {
        Ok(Ok(o)) => o,
        Ok(Err(e)) => {
            engine_core::log::warn!("story event {}: {e}", ev.kind);
            return;
        }
        Err(_) => return,
    };
    // Counting first: a quest an event starts doesn't count that same event.
    for id in &count {
        let hits: Vec<usize> = out[id]["on"]
            .as_array()
            .map(|a| {
                a.iter()
                    .enumerate()
                    .filter(|(_, v)| v.as_bool() == Some(true))
                    .map(|(i, _)| i)
                    .collect()
            })
            .or_else(|| {
                out[id]["on"].as_object().map(|o| {
                    o.iter()
                        .filter(|(_, v)| v.as_bool() == Some(true))
                        .filter_map(|(k, _)| k.parse::<usize>().ok().map(|i| i - 1))
                        .collect()
                })
            })
            .unwrap_or_default();
        let objectives = world
            .resource::<QuestBook>()
            .def(id)
            .map(|d| d.all_objectives())
            .unwrap_or_default();
        let hits: Vec<usize> = hits
            .into_iter()
            .filter(|&i| {
                objectives
                    .get(i)
                    .and_then(|o| o.on.as_ref())
                    .is_some_and(|m| m.event == ev.kind)
            })
            .collect();
        if !hits.is_empty() {
            world.resource_mut::<QuestBook>().count_event(ev, id, &hits);
        }
    }
    // Starting: by priority, each pool starting one (the least run, then the longest ago).
    let mut wants: Vec<QuestDef> = start
        .iter()
        .filter(|id| out[id.as_str()]["start"].as_bool() == Some(true))
        .filter_map(|id| world.resource::<QuestBook>().def(id).cloned())
        .collect();
    wants.sort_by_key(|a| std::cmp::Reverse(a.priority));
    let mut pools_done: Vec<String> = Vec::new();
    let mut by_pool: BTreeMap<String, Vec<QuestDef>> = BTreeMap::new();
    for d in wants {
        if d.pool.is_empty() {
            let chance = d.start_on.as_ref().and_then(|m| m.chance).unwrap_or(1.0);
            if chance < 1.0 {
                let r = world
                    .get_resource_or_insert_with(crate::quest_world::StoryWorld::default)
                    .random();
                if r >= chance {
                    continue;
                }
            }
            if let Err(e) = start_quest(world, &d.id, Some(ev)) {
                engine_core::log::info!("story event {}: {e}", ev.kind);
            }
        } else {
            by_pool.entry(d.pool.clone()).or_default().push(d);
        }
    }
    for (pool, mut list) in by_pool {
        // One job of a pool at a time: the board offers the next once this one is done.
        let busy = {
            let b = world.resource::<QuestBook>();
            b.defs
                .iter()
                .any(|d| d.pool == pool && b.state(&d.id) == QuestState::Active)
        };
        if busy || pools_done.contains(&pool) {
            continue;
        }
        let key = |world: &World, d: &QuestDef| {
            let r = world
                .resource::<QuestBook>()
                .runs
                .get(&d.id)
                .cloned()
                .unwrap_or_default();
            (r.times, r.ended_at.unwrap_or(-1.0))
        };
        // Shuffled first, so ties go either way.
        for i in (1..list.len()).rev() {
            let r = world
                .get_resource_or_insert_with(crate::quest_world::StoryWorld::default)
                .random();
            list.swap(i, (r * (i + 1) as f64) as usize);
        }
        list.sort_by(|a, b| {
            let (ka, kb) = (key(world, a), key(world, b));
            ka.0.cmp(&kb.0).then(ka.1.total_cmp(&kb.1))
        });
        for d in list {
            match start_quest(world, &d.id, Some(ev)) {
                Ok(()) => {
                    pools_done.push(pool.clone());
                    break;
                }
                Err(e) => engine_core::log::info!("story event {} (pool {pool}): {e}", ev.kind),
            }
        }
    }
}

/// Evaluates the quests' conditions and applies them, and (unless `quests_only`) runs the
/// conversations a frame: `story.luau`'s `__story_tick`.
pub(crate) fn tick(world: &mut World, quests_only: bool) {
    let pending = world
        .get_resource::<QuestBook>()
        .map(|b| b.pending())
        .unwrap_or_default();
    let talking = !quests_only
        && world
            .get_resource::<StoryRuns>()
            .is_some_and(|r| r.runs.iter().any(|x| !x.done));
    if pending.is_empty() && !talking {
        return;
    }
    let out = crate::with_runtime(world, |world, rt, _| {
        let _lent = crate::access::lend_world(&rt.lua, world);
        let f: mlua::Function = rt.lua.named_registry_value(TICK)?;
        let ids = rt.lua.create_sequence_from(pending.iter().cloned())?;
        let r: mlua::Value = f.call((ids, quests_only))?;
        crate::convert::to_json(&r)
    });
    let out = match out {
        Ok(Ok(out)) => out,
        Ok(Err(e)) => {
            engine_core::log::warn!("story: {e}");
            return;
        }
        Err(_) => return,
    };
    let evals = &out["quests"];
    let mut facts = world.remove_resource::<StoryFacts>().unwrap_or_default();
    let mut starts = Vec::new();
    if let Some(mut book) = world.get_resource_mut::<QuestBook>() {
        for id in &pending {
            if let Some(e) = evals.get(id)
                && book.apply(&mut facts, id, e)
            {
                starts.push(id.clone());
            }
        }
    }
    world.insert_resource(facts);
    // Quests whose start_when holds start now, their roles filled (one whose roles can't
    // fill tries again a second later).
    let now = world
        .get_resource::<engine_core::prelude::Time>()
        .map(|t| t.elapsed_secs_f64())
        .unwrap_or(0.0);
    let mut started = Vec::new();
    for id in starts {
        let wait = world
            .resource::<QuestBook>()
            .blocked
            .get(&id)
            .is_some_and(|(t, _)| now < *t);
        if wait {
            continue;
        }
        match start_quest(world, &id, None) {
            Ok(()) => {
                world.resource_mut::<QuestBook>().blocked.remove(&id);
                started.push(id);
            }
            Err(e) => {
                let mut b = world.resource_mut::<QuestBook>();
                if b.blocked.get(&id).is_none_or(|(_, m)| m != &e) {
                    engine_core::log::info!("{e}");
                }
                b.blocked.insert(id, (now + 1.0, e));
            }
        }
    }
    if !started.is_empty() && !quests_only {
        // Their objectives and exits, this frame.
        tick(world, true);
    }
    if quests_only {
        return;
    }
    // Conversations the VM no longer has (Stop dropped it) are over.
    let live: Vec<u64> = out["live"]
        .as_array()
        .map(|a| a.iter().filter_map(Json::as_u64).collect())
        .unwrap_or_default();
    if let Some(mut runs) = world.get_resource_mut::<StoryRuns>()
        && runs.runs.iter().any(|r| !r.done && !live.contains(&r.id))
    {
        for r in runs.runs.iter_mut() {
            if !r.done && !live.contains(&r.id) {
                r.done = true;
            }
        }
        runs.version += 1;
    }
}

/// Sends the quests' changes to the UI module's journal and HUD tracker (when it is there),
/// and plays the cutscenes of the stages started.
pub(crate) fn send_to_journal(world: &mut World) {
    let mirror = world
        .get_resource_mut::<QuestBook>()
        .map(|mut b| std::mem::take(&mut b.mirror))
        .unwrap_or_default();
    for (name, args) in mirror {
        let there = world
            .get_resource::<engine_core::registry::ApiRegistry>()
            .is_some_and(|r| r.get(&name).is_some());
        if there && let Err(e) = call_api(world, &name, args) {
            engine_core::log::warn!("quests: {name}: {e}");
        }
    }
}

/// The world markers over the quests' objectives (the UI module's `hud.marker`): one over
/// each place that an objective of a stage a quest is in points at (`at`, `reach`), kept while
/// it is to be done. Skyrim's quest targets and The Witcher 3's objective pins, from the quest
/// file instead of a script.
#[derive(Resource, Debug, Default)]
pub struct QuestMarkers {
    /// (quest, objective index in [`QuestDef::all_objectives`]) to its markers.
    pub shown: BTreeMap<(String, usize), Vec<Entity>>,
    /// When an objective whose place isn't in the world yet is looked for again.
    retry: BTreeMap<(String, usize), f64>,
}

/// Each objective to be done in a stage a quest is in, with a place: its key, the objective
/// and the quest's title.
fn marked_objectives(book: &QuestBook) -> Vec<((String, usize), ObjectiveDef, String)> {
    let mut want = Vec::new();
    for d in &book.defs {
        let Some(run) = book.runs.get(&d.id) else {
            continue;
        };
        if run.state != QuestState::Active {
            continue;
        }
        let stages = d.stage_list();
        let offsets = d.offsets();
        for name in &run.active {
            let Some(k) = stages.iter().position(|s| &s.id == name) else {
                continue;
            };
            for (j, o) in stages[k].objectives.iter().enumerate() {
                let i = offsets[k] + j;
                let target = o.target_in(&run.roles);
                if !target.is_null() && !run.done.get(i).copied().unwrap_or(false) {
                    // As it is shown: its target and text with the roles filled in, in the
                    // language shown.
                    let w = &book.words;
                    let mut shown = o.clone();
                    shown.at = target;
                    shown.reach = None;
                    shown.text = fill_text(
                        &w.text(&format!("quest:{}:{name}:{j}", d.id), &o.text),
                        &run.roles,
                    );
                    let title = w.text(&format!("quest:{}:title", d.id), &d.title);
                    want.push(((d.id.clone(), i), shown, fill_text(&title, &run.roles)));
                }
            }
        }
    }
    want
}

/// Puts up and takes down the quests' markers (after the quests' tick).
fn sync_markers(world: &mut World) {
    let has_ui = world
        .get_resource::<engine_core::registry::ApiRegistry>()
        .is_some_and(|r| r.get("hud.marker").is_some());
    if !has_ui {
        return;
    }
    let want = world
        .get_resource::<QuestBook>()
        .map(marked_objectives)
        .unwrap_or_default();
    if want.is_empty() && !world.contains_resource::<QuestMarkers>() {
        return;
    }
    let now = world
        .get_resource::<engine_core::prelude::Time>()
        .map(|t| t.elapsed_secs() as f64)
        .unwrap_or(0.0);
    let mut marks = world.remove_resource::<QuestMarkers>().unwrap_or_default();
    let keys: Vec<&(String, usize)> = want.iter().map(|w| &w.0).collect();
    // Gone are those no longer wanted, and those whose marker went with the scene (put up
    // again).
    let stale: Vec<(String, usize)> = marks
        .shown
        .iter()
        .filter(|(k, v)| !keys.contains(k) || v.iter().any(|e| world.get_entity(*e).is_err()))
        .map(|(k, _)| k.clone())
        .collect();
    for k in stale {
        for e in marks.shown.remove(&k).unwrap_or_default() {
            if let Ok(ent) = world.get_entity_mut(e) {
                ent.despawn();
            }
        }
    }
    marks.retry.retain(|k, _| keys.contains(&k));
    // The same places on the UI's map, when the world is tied to it.
    let points: Vec<(String, String, String, engine_core::math::DVec3)> = want
        .iter()
        .filter_map(|((q, i), o, title)| {
            Some((
                crate::quest_world::poi_id(q, *i),
                o.text.clone(),
                title.clone(),
                target_pos(world, &o.target())?,
            ))
        })
        .collect();
    crate::quest_world::sync_map(world, &points);
    for (key, o, title) in &want {
        if marks.shown.contains_key(key) || marks.retry.get(key).is_some_and(|t| now < *t) {
            continue;
        }
        match objective_markers(world, o, title) {
            Some(made) => {
                marks.shown.insert(key.clone(), made);
            }
            None => {
                marks.retry.insert(key.clone(), now + 1.0);
            }
        }
    }
    world.insert_resource(marks);
}

/// Where an objective's target is: its (first) entity, its position, or its place's middle.
pub fn target_pos(world: &mut World, target: &Json) -> Option<engine_core::math::DVec3> {
    match target {
        Json::String(n) => {
            let e = named(world, n)?;
            crate::quest_world::pos_of(world, e)
        }
        Json::Array(a) if a.iter().all(Json::is_string) => {
            let n = a.first()?.as_str()?;
            let e = named(world, n)?;
            crate::quest_world::pos_of(world, e)
        }
        Json::Array(a) => {
            let v: Vec<f64> = a.iter().filter_map(Json::as_f64).collect();
            (v.len() == 3).then(|| engine_core::math::DVec3::new(v[0], v[1], v[2]))
        }
        Json::Object(o) => {
            let id = o.get("place")?.as_str()?;
            let p = world
                .get_resource::<crate::quest_world::StoryWorld>()?
                .place(id)?
                .clone();
            crate::quest_world::place_center(world, &p)
        }
        _ => None,
    }
}

/// The markers of one objective: over each entity it names (2 m up), or at its position (a
/// place's middle). `None` while a named entity isn't in the world.
fn objective_markers(world: &mut World, o: &ObjectiveDef, quest: &str) -> Option<Vec<Entity>> {
    let mut target = o.target();
    if target.is_object() {
        let p = target_pos(world, &target)?;
        target = json!([p.x, p.y, p.z]);
    }
    let names: Vec<String> = match &target {
        Json::String(s) => vec![s.clone()],
        Json::Array(a) if a.iter().all(Json::is_string) => a
            .iter()
            .filter_map(|s| s.as_str().map(str::to_string))
            .collect(),
        _ => Vec::new(),
    };
    let base = json!({
        "title": o.text,
        "subtitle": quest,
        "icon": "marker_quest",
        "clamp": true,
    });
    let mut args = Vec::new();
    if names.is_empty() {
        let p: Vec<f64> = target
            .as_array()
            .map(|a| a.iter().filter_map(Json::as_f64).collect())
            .unwrap_or_default();
        if p.len() != 3 {
            return Some(Vec::new());
        }
        let mut a = base.clone();
        a["position"] = json!(p);
        args.push(a);
    }
    for n in &names {
        named(world, n)?;
        let mut a = base.clone();
        a["entity"] = json!(n);
        a["offset"] = json!([0.0, 2.0, 0.0]);
        args.push(a);
    }
    let mut made = Vec::new();
    for a in args {
        match call_api(world, "hud.marker", a) {
            Ok(out) => made.extend(out["entity"].as_u64().and_then(Entity::try_from_bits)),
            Err(e) => engine_core::log::warn!("quest marker \"{}\": {e}", o.text),
        }
    }
    Some(made)
}

/// Takes the quests' markers down (scripts stopped).
pub fn clear_markers(world: &mut World) {
    let Some(marks) = world.remove_resource::<QuestMarkers>() else {
        return;
    };
    for e in marks.shown.into_values().flatten() {
        if let Ok(ent) = world.get_entity_mut(e) {
            ent.despawn();
        }
    }
}

/// `{dice, difficulty, luck}` (any of them) into [`StorySettings`].
fn apply_settings(world: &mut World, args: &Json) -> Result<StorySettings, String> {
    let mut st = world.get_resource_or_insert_with(StorySettings::default);
    if let Some(d) = args.get("dice").and_then(Json::as_str) {
        if !matches!(d, "auto" | "2d6" | "d20" | "rpg") {
            return Err(format!(
                "dice \"{d}\": use \"auto\", \"2d6\", \"d20\" or \"rpg\""
            ));
        }
        st.dice = d.to_string();
    }
    match args.get("map") {
        Some(Json::Null) => st.map = None,
        Some(m @ Json::Object(_)) => {
            let mut link: crate::quest_world::MapLink =
                serde_json::from_value(m.clone()).map_err(|e| format!("map: {e}"))?;
            if link.planet.is_empty() {
                return Err("map: name its \"planet\" (map.systems lists them)".into());
            }
            if link.meters_per_degree <= 0.0 {
                link.meters_per_degree = 111_000.0;
            }
            st.map = Some(link);
        }
        _ => {}
    }
    if let Some(d) = args.get("difficulty").and_then(Json::as_str) {
        if !matches!(d, "easy" | "normal" | "hard") {
            return Err(format!(
                "difficulty \"{d}\": use \"easy\", \"normal\" or \"hard\""
            ));
        }
        st.difficulty = d.to_string();
    }
    if let Some(l) = args.get("luck").and_then(Json::as_bool) {
        st.luck = l;
    }
    Ok(st.clone())
}

/// Whether the player (the `Interactor`) stands within `meters` of the entity named `name`
/// (on the ground: height doesn't count).
pub fn player_near(world: &mut World, name: &str, meters: f64) -> bool {
    let Some(p) = crate::spots::find_chooser(world, None) else {
        return false;
    };
    let Some(e) = cast(world, name) else {
        // A room's name (engine_world's interiors): inside it.
        if let Some(at) = crate::quest_world::pos_of(world, p)
            && let Some(room) = world
                .get_resource::<engine_world::Indoors>()
                .and_then(|i| i.room(name))
        {
            return room.contains(at);
        }
        // A place's id: inside it (or within `meters` of its edge).
        let place = world
            .get_resource::<crate::quest_world::StoryWorld>()
            .and_then(|s| s.place(name).cloned());
        return match place {
            Some(pl) => {
                let c = crate::quest_world::place_center(world, &pl);
                let at = crate::quest_world::pos_of(world, p);
                match (c, at) {
                    (Some(c), Some(a)) => {
                        let d = c - a;
                        (d.x * d.x + d.z * d.z).sqrt() <= pl.radius_m().max(meters)
                    }
                    _ => false,
                }
            }
            None => false,
        };
    };
    let at = |e: Entity| crate::cutscene::world_pose(world, e).map(|t| t.translation);
    match (at(p), at(e)) {
        (Some(a), Some(b)) => {
            let d = b - a;
            d.x * d.x + d.z * d.z <= meters * meters
        }
        _ => false,
    }
}

/// The entity named `name`.
pub(crate) fn named(world: &mut World, name: &str) -> Option<Entity> {
    world
        .query::<(Entity, &Name)>()
        .iter(world)
        .find(|(_, n)| n.as_str() == name)
        .map(|(e, _)| e)
}

/// The one a line's speaker or a stage direction names: by name, else whoever has that Talk
/// tag (a line by "Innkeeper" is said by the game's innkeeper, whatever her name is).
pub(crate) fn cast(world: &mut World, name: &str) -> Option<Entity> {
    named(world, name).or_else(|| {
        let tag = name.trim().to_lowercase().replace(' ', "_");
        if tag.is_empty() {
            return None;
        }
        world
            .query::<(Entity, &crate::quest_world::Talk)>()
            .iter(world)
            .find(|(_, t)| t.tags.contains(&tag))
            .map(|(e, _)| e)
    })
}

// ------------------------------------------------------------------------------- the API

pub(crate) fn describe_quests(world: &World) -> Json {
    let Some(book) = world.get_resource::<QuestBook>() else {
        return json!([]);
    };
    let list: Vec<Json> = book
        .defs
        .iter()
        .map(|d| {
            let run = book.runs.get(&d.id).cloned().unwrap_or_default();
            let offsets = d.offsets();
            let objectives = |k: usize, list: &[ObjectiveDef]| {
                list.iter()
                    .enumerate()
                    .map(|(j, o)| {
                        let i = offsets[k] + j;
                        json!({
                            "text": o.text,
                            "done_when": o.done_condition(),
                            "progress": run.progress.get(i),
                            "count": o.count.max(1),
                            "done": run.done.get(i),
                            "optional": o.optional,
                            "at": o.target(),
                        })
                    })
                    .collect::<Vec<_>>()
            };
            let mut q = json!({
                "id": d.id,
                "title": d.title,
                "state": run.state.name(),
                "start_when": d.start_when,
                "error": run.error,
                "objectives": objectives(0, &d.stage_list()[0].objectives),
                // What filled its roles (`{"den": "old_well"}`), as text shows them, and how
                // often it ran (a radiant job comes back).
                "roles": run.roles.iter().map(|(k, f)| (k.clone(), json!(f.name))).collect::<serde_json::Map<_, _>>(),
                "roles_text": run.roles.iter().map(|(k, f)| (k.clone(), json!(f.text))).collect::<serde_json::Map<_, _>>(),
                "title_text": fill_text(&d.title, &run.roles),
                "times": run.times,
                "pool": d.pool,
                "start_on": d.start_on.as_ref().map(|e| json!({"event": e.event, "when": e.when})),
                "repeat_hours": d.repeat.as_ref().map(|r| r.after_hours),
                // What it promises and what it paid (standing.rs).
                "rewards": d.rewards,
                "paid": run.paid,
            });
            if d.staged() {
                q["stages"] = d
                    .stages
                    .iter()
                    .enumerate()
                    .map(|(k, st)| {
                        json!({
                            "id": st.id,
                            "log": st.log,
                            "objectives": objectives(k, &st.objectives),
                            "next": st.next.iter().map(|x| json!({"to": x.to, "when": x.when})).collect::<Vec<_>>(),
                            "after": st.after,
                            "set": st.set,
                            "complete": st.complete,
                            "fail": st.fail,
                            "cutscene": st.cutscene,
                            "rewards": st.rewards,
                            "position": st.position.map(|(x, y)| [x, y]),
                        })
                    })
                    .collect::<Vec<_>>()
                    .into();
                q["active"] = json!(run.active);
                q["passed"] = json!(run.passed);
            }
            q
        })
        .collect();
    json!(list)
}

pub(crate) fn register(app: &mut engine_core::App) {
    app.register_api(
        "story.facts",
        "The story's facts (what dialogue reads as $name and scripts as facts.name), how many \
         times each node was left, and the quests' states. {set: {name: value}} changes them \
         (null removes one); {clear: true} forgets them all.",
        r#"{"set": {"runes_lit": 2}}"#,
        |world, args| {
            let mut f = world.get_resource_or_insert_with(StoryFacts::default);
            if args.get("clear").and_then(Json::as_bool) == Some(true) {
                *f = StoryFacts {
                    version: f.version + 1,
                    ..Default::default()
                };
            }
            if let Some(set) = args.get("set").and_then(Json::as_object) {
                for (k, v) in set {
                    f.set(k, v.clone());
                }
            }
            let f = f.clone();
            Ok(json!({ "facts": f.values, "visited": f.visits }))
        },
    );
    app.register_api(
        "story.start",
        "Starts a conversation: {path: \"dialogue/keeper\", node: \"Start\", owner: \"Keeper\" \
         (the entity whose script runs its commands), chooser (the entity that walks to \
         #spot: options; the player), headless: false, step: false}. It shows \
         in the UI's conversation screen (the log with headless or without the UI module; \
         step waits after each line for story.choose) and returns its id.",
        r#"{"path": "dialogue/keeper", "node": "Start", "owner": "Keeper"}"#,
        |world, args| {
            let path = args
                .get("path")
                .and_then(Json::as_str)
                .ok_or("pass the .yarn file as \"path\"")?
                .to_string();
            let node = args
                .get("node")
                .and_then(Json::as_str)
                .unwrap_or("Start")
                .to_string();
            let headless = args
                .get("headless")
                .and_then(Json::as_bool)
                .unwrap_or(false);
            let step = args.get("step").and_then(Json::as_bool).unwrap_or(false);
            let owner = match args.get("owner").and_then(Json::as_str) {
                Some(name) => {
                    Some(named(world, name).ok_or_else(|| format!("there is no entity '{name}'"))?)
                }
                None => None,
            };
            let chooser = match args.get("chooser").and_then(Json::as_str) {
                Some(name) => {
                    Some(named(world, name).ok_or_else(|| format!("there is no entity '{name}'"))?)
                }
                None => None,
            };
            crate::with_runtime(world, |world, rt, _| {
                let _lent = crate::access::lend_world(&rt.lua, world);
                let start: mlua::Table = rt.lua.globals().get("dialogue")?;
                let f: mlua::Function = start.get("start")?;
                let opts = rt.lua.create_table()?;
                opts.set("headless", headless)?;
                opts.set("step", step)?;
                if let Some(e) = owner {
                    opts.set("owner", crate::entity::EntityRef(e))?;
                }
                if let Some(e) = chooser {
                    opts.set("chooser", crate::entity::EntityRef(e))?;
                }
                let h: mlua::Table = f.call((path, node, opts))?;
                h.get::<u64>("id")
            })?
            .map(|id| json!({ "id": id }))
            .map_err(|e| e.to_string())
        },
    );
    app.register_api(
        "story.scene",
        "Plays a .yarn node as a scene: its lines said over the speakers' heads while the \
         player walks about, each waiting while the player is out of earshot of its speaker: \
         {path, node: \"Start\", owner: \"Kit Fenn\" (whose script runs its commands; an actor), \
         actors: [names] (one dying ends it), earshot: 14 (m; 0 never waits), pace: 1}. \
         Returns its id.",
        r#"{"path": "dialogue/valley/courier", "node": "Dying", "owner": "Kit Fenn"}"#,
        |world, args| {
            let path = args
                .get("path")
                .and_then(Json::as_str)
                .ok_or("pass the .yarn file as \"path\"")?
                .to_string();
            crate::quest_do::start_scene(world, &path, &args).map(|id| json!({ "id": id }))
        },
    );
    app.register_api(
        "story.state",
        "The conversations: the newest one going (its node, the line shown, its options and \
         their skill checks with the odds, what it waits for, the nodes it went through, the \
         last roll) and the others, the choices made by walking open now (spots: each \
         option's spot, where it is, whether the player stands in it and how far its ring \
         filled, the seconds left, who is watching), rolls shown over rings, the barks being \
         said, and how checks roll. {id} for one.",
        "{}",
        |world, args| {
            let spots = crate::spots::describe(world);
            let rolls = crate::spots::describe_rolls(world);
            let barks = world
                .get_resource::<StoryBarks>()
                .map(|b| json!(b.lines))
                .unwrap_or_else(|| json!([]));
            let settings = world
                .get_resource::<StorySettings>()
                .cloned()
                .unwrap_or_default();
            let luck = world
                .get_resource::<StoryFacts>()
                .map(|f| f.luck)
                .unwrap_or(0);
            let runs = world.get_resource_or_insert_with(StoryRuns::default);
            if let Some(id) = args.get("id").and_then(Json::as_u64) {
                return runs
                    .get(id)
                    .map(|r| json!(r))
                    .ok_or_else(|| format!("no conversation {id}"));
            }
            Ok(json!({
                "current": runs.current(),
                "all": runs.runs,
                "spots": spots,
                "rolls": rolls,
                "barks": barks,
                "checks": { "settings": settings, "luck": luck },
            }))
        },
    );
    app.register_api(
        "story.settings",
        "How skill checks roll: {dice: \"2d6\" (Disco Elysium: double six passes, double one \
         fails) or \"d20\" (natural 20 and 1), difficulty: \"easy\" | \"normal\" | \"hard\" \
         (−2, 0, +2 on every difficulty), luck: true (+1 on a check for each failed in a \
         row)}. Returns them; {} reads.",
        r#"{"difficulty": "easy"}"#,
        |world, args| {
            let st = apply_settings(world, &args)?;
            Ok(json!(st))
        },
    );
    app.register_api(
        "story.bark",
        "Says a node's lines as barks, over each speaker's head, while play goes on: {path: \
         \"dialogue/muster\", node: \"Murmur\", owner: \"Captain\" (whose children are \
         looked in first for the speakers)}. Of a node group, the one that fits best. Returns \
         its id (null when no node fits).",
        r#"{"path": "dialogue/muster", "node": "Murmur", "owner": "Captain"}"#,
        |world, args| {
            let path = args
                .get("path")
                .and_then(Json::as_str)
                .ok_or("pass the .yarn file as \"path\"")?
                .to_string();
            let node = args
                .get("node")
                .and_then(Json::as_str)
                .ok_or("pass the node as \"node\"")?
                .to_string();
            let owner = match args.get("owner").and_then(Json::as_str) {
                Some(name) => {
                    Some(named(world, name).ok_or_else(|| format!("there is no entity '{name}'"))?)
                }
                None => None,
            };
            crate::with_runtime(world, |world, rt, _| {
                let _lent = crate::access::lend_world(&rt.lua, world);
                let d: mlua::Table = rt.lua.globals().get("dialogue")?;
                let f: mlua::Function = d.get("bark")?;
                let opts = rt.lua.create_table()?;
                if let Some(e) = owner {
                    opts.set("owner", crate::entity::EntityRef(e))?;
                }
                let h: Option<mlua::Table> = f.call((path, node, opts))?;
                match h {
                    Some(h) => h.get::<Option<u64>>("id"),
                    None => Ok(None),
                }
            })?
            .map(|id| json!({ "id": id }))
            .map_err(|e| e.to_string())
        },
    );
    app.register_api(
        "story.choose",
        "Picks an option (1 is the first) in a conversation: {index, id}; the newest one \
         without id. Index 0 goes on past a line of a conversation started with step. \
         {pass: true|false} decides the option's skill check instead of the dice.",
        r#"{"index": 1}"#,
        |world, args| {
            let index = args
                .get("index")
                .and_then(Json::as_u64)
                .ok_or("pass the option as \"index\" (1 is the first)")?
                as usize;
            let pass = args.get("pass").and_then(Json::as_bool);
            let mut runs = world.get_resource_or_insert_with(StoryRuns::default);
            let id = match args.get("id").and_then(Json::as_u64) {
                Some(id) => id,
                None => runs
                    .current()
                    .map(|r| r.id)
                    .ok_or("no conversation is going")?,
            };
            runs.choose_forced(id, index, pass);
            Ok(json!({ "ok": true, "id": id }))
        },
    );
    app.register_api(
        "story.stop",
        "Stops a conversation ({id}; the newest without one).",
        "{}",
        |world, args| {
            let mut runs = world.get_resource_or_insert_with(StoryRuns::default);
            let id = match args.get("id").and_then(Json::as_u64) {
                Some(id) => id,
                None => runs
                    .current()
                    .map(|r| r.id)
                    .ok_or("no conversation is going")?,
            };
            runs.stops.push(id);
            Ok(json!({ "ok": true }))
        },
    );
    app.register_api(
        "story.quests",
        "The quests (.quest files): each one's state, objectives, conditions and progress, \
         and for a quest of stages each stage, the ones it is in (active) and went through \
         (passed). {start: id}, {complete: id} or {fail: id} moves one by hand, {id, stage} \
         puts it in a stage; {reset: true} makes them all inactive again.",
        r#"{"start": "sealed_bridge"}"#,
        |world, args| {
            let root = crate::scripts_root(world);
            {
                let mut book = world.get_resource_or_insert_with(QuestBook::default);
                book.reload(&root);
                if args.get("reset").and_then(Json::as_bool) == Some(true) {
                    book.runs.clear();
                }
            }
            if args.get("reset").and_then(Json::as_bool) == Some(true) {
                if let Some(mut sw) = world.get_resource_mut::<crate::quest_world::StoryWorld>() {
                    sw.standing.clear();
                    sw.errands.clear();
                }
                crate::quest_do::restore_standing(world);
            }
            if let Some(id) = args.get("start").and_then(Json::as_str) {
                start_quest(world, id, None)?;
            }
            for (key, failed) in [("complete", false), ("fail", true)] {
                if let Some(id) = args.get(key).and_then(Json::as_str) {
                    let mut facts = world.remove_resource::<StoryFacts>().unwrap_or_default();
                    world
                        .resource_mut::<QuestBook>()
                        .finish(&mut facts, id, failed);
                    world.insert_resource(facts);
                }
            }
            if let (Some(id), Some(stage)) = (
                args.get("id").and_then(Json::as_str),
                args.get("stage").and_then(Json::as_str),
            ) {
                set_stage_now(world, id, stage)?;
            }
            // Where they stand now, in the journal now (not after the next frame).
            if !world.contains_resource::<crate::ScriptsRunning>() {
                tick(world, true);
            }
            send_to_journal(world);
            Ok(describe_quests(world))
        },
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn expressions_become_luau() {
        assert_eq!(compile_expr("$gold > 3").unwrap(), "S.lt(3, F[\"gold\"])");
        assert_eq!(
            compile_expr("$a and not $b or $c == \"x\"").unwrap(),
            "((F[\"a\"] and (not F[\"b\"])) or S.eq(F[\"c\"], \"x\"))"
        );
        assert_eq!(
            compile_expr("visited(\"Gate\") is false").unwrap(),
            "S.eq(S:call(\"visited\", \"Gate\"), false)"
        );
        assert_eq!(
            compile_expr("-$x * 2").unwrap(),
            "S.mul(S.neg(F[\"x\"]), 2)"
        );
        assert!(
            compile_expr("gold > 3").is_err(),
            "a bare word is a mistake"
        );
        assert!(compile_expr("($a").is_err());
        assert_eq!(specificity("$a and $b > 2"), 2);
    }

    /// Options right after a line group (or a line group after options) at the same indent
    /// are their own block: the group says its line, then the options show.
    #[test]
    fn options_after_a_line_group_are_their_own_block() {
        let src = "title: Start\n---\n=> Back again?\n=> Hello. <<if $met>>\n-> Ask\n    \
                   Ask away.\n-> Leave\n===\n";
        let c = compile_yarn(src, "dialogue/x.yarn");
        assert!(c.problems.is_empty(), "{:?}", c.problems);
        let lines: Vec<&str> = c.luau.lines().collect();
        assert!(
            lines[3].ends_with("__g:run() if __r then return __r end end"),
            "{}",
            c.luau
        );
        assert!(
            lines[4].starts_with("do local __o = S:options()"),
            "{}",
            c.luau
        );
    }

    #[test]
    fn options_name_their_spots_and_sets() {
        let src = "title: Start\n---\nWho speaks?\n-> Stay <<if $a>> #spot:rank #fallback\n    \
                   -> Inner #spot:x\n    -> Other\n-> Go #spot:front\n-> Talk\n===\n";
        let c = compile_yarn(src, "dialogue/x.yarn");
        assert!(c.problems.is_empty(), "{:?}", c.problems);
        let o = &c.nodes[0].options;
        let seen: Vec<(u32, u32, &str, Option<&str>, bool)> = o
            .iter()
            .map(|o| {
                (
                    o.set,
                    o.line,
                    o.text.as_str(),
                    o.spot.as_deref(),
                    o.fallback,
                )
            })
            .collect();
        assert_eq!(
            seen,
            vec![
                (4, 4, "Stay", Some("rank"), true),
                (5, 5, "Inner", Some("x"), false),
                (5, 6, "Other", None, false),
                (4, 7, "Go", Some("front"), false),
                (4, 8, "Talk", None, false),
            ]
        );
    }

    #[test]
    fn a_yarn_file_compiles_line_for_line() {
        let src = "title: Start\n---\nKeeper: Hello, {$name}. #greet\n<<if $gold >= 3>>\n\
                   Keeper: Rich today.\n<<else>>\nKeeper: Poor today.\n<<endif>>\n-> Ask\n    \
                   Keeper: Ask away.\n    <<jump Other>>\n-> Leave <<if $x>>\n<<set $met to true>>\n\
                   ===\ntitle: Other\n---\n<<open_gate 2 \"slow\">>\n===\n";
        let c = compile_yarn(src, "dialogue/t.yarn");
        assert!(c.problems.is_empty(), "{:?}", c.problems);
        let lines: Vec<&str> = c.luau.lines().collect();
        // A said text goes through the translation tables by its id (where it is, as it has
        // no #line: tag), with its values in order.
        assert!(
            lines[2].contains(
                "S:line(\"Keeper\", S:tr(\"dialogue/t.yarn:Start:L3\", \"Hello, {$name}.\", \
                 {S.text(F[\"name\"])})"
            ),
            "{}",
            lines[2]
        );
        assert!(lines[2].contains("{\"greet\"}"));
        assert!(lines[3].starts_with("if S.le(3, F[\"gold\"]) then"));
        assert!(
            lines[8].contains("S:options()")
                && lines[8].contains("__o:add(S:tr(\"dialogue/t.yarn:Start:L9\", \"Ask\", nil)")
        );
        assert!(lines[10].contains("S:jump(\"Other\")"));
        assert!(lines[11].starts_with(
            "end) __o:add(S:tr(\"dialogue/t.yarn:Start:L12\", \"Leave\", nil), F[\"x\"]"
        ));
        assert!(
            lines[12].starts_with("end) local __r = __o:pick()")
                || lines[11].contains("__o:pick()")
        );
        assert!(lines[16].contains("S:command(\"open_gate\", {2, \"slow\"}, 17)"));
        assert_eq!(c.nodes.len(), 2);
        assert_eq!(c.nodes[0].links, vec![("Other".into(), "Ask".into(), 11)]);
        assert_eq!(c.nodes[0].lines[0], (3, "Keeper: Hello, {$name}.".into()));
    }

    #[test]
    fn mistakes_name_their_line() {
        let src = "title: A\n---\n<<if $x>>\nHi\n===\ntitle: A\n---\n<<jump Nowhere>>\n===\n";
        let c = compile_yarn(src, "t.yarn");
        let lines: Vec<u32> = c.problems.iter().map(|p| p.line).collect();
        assert!(lines.contains(&3), "unclosed if: {:?}", c.problems);
        assert!(lines.contains(&6), "second node called A: {:?}", c.problems);
        assert!(lines.contains(&8), "no node Nowhere: {:?}", c.problems);
    }
}
