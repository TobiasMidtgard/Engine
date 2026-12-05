//! Records as a spreadsheet: CSV and TSV in and out, the three-way merge of a sheet that comes
//! back, bulk operations on many records, and the table's search queries.
//!
//! A sheet's first column is `id`, then one column per field. A cell holds a string as written,
//! a number or `true`/`false` as text, and a list or object as compact JSON; an empty cell is a
//! field the record leaves out.
//!
//! When a sheet comes back, each cell is weighed against two others, as a source-control merge
//! does (the approach of Unreal's DataTable Merge, round notes in editor-import.md): the value at
//! export (the base, kept beside the sheet in `.editor/sheets/`), the value now in the editor
//! (loaded records plus unsaved edits), and the sheet's. A cell only the sheet changed is
//! applied; one only the editor changed is kept; one both changed differently is a conflict,
//! decided cell by cell. Without a base (a sheet made elsewhere, a paste from another program),
//! every differing filled cell applies and empty cells leave fields alone.

use std::collections::BTreeMap;

use serde_json::{Map, Number, Value};

/// A record's fields by id.
pub type Rows = BTreeMap<String, Map<String, Value>>;

// ------------------------------------------------------------------------- CSV

/// The separator a sheet's text uses: a tab (a paste from a spreadsheet), `;` (Excel where the
/// decimal mark is a comma, as in Norway) or `,`.
pub fn detect_separator(text: &str) -> char {
    let first = text.lines().next().unwrap_or("");
    if first.contains('\t') {
        '\t'
    } else if first.matches(';').count() > first.matches(',').count() {
        ';'
    } else {
        ','
    }
}

/// Reads CSV (RFC 4180: quoted cells may hold separators, quotes doubled, line breaks).
pub fn read(text: &str, sep: char) -> Result<Vec<Vec<String>>, String> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let mut rows = Vec::new();
    let mut row = Vec::new();
    let mut cell = String::new();
    let mut quoted = false;
    let mut chars = text.chars().peekable();
    let mut line = 1;
    let mut started = false;
    while let Some(c) = chars.next() {
        if quoted {
            match c {
                '"' if chars.peek() == Some(&'"') => {
                    chars.next();
                    cell.push('"');
                }
                '"' => quoted = false,
                '\n' => {
                    line += 1;
                    cell.push('\n');
                }
                '\r' => {}
                c => cell.push(c),
            }
            continue;
        }
        match c {
            '"' if cell.is_empty() => {
                quoted = true;
                started = true;
            }
            c if c == sep => {
                row.push(std::mem::take(&mut cell));
                started = true;
            }
            '\r' => {}
            '\n' => {
                line += 1;
                if started || !cell.is_empty() {
                    row.push(std::mem::take(&mut cell));
                    rows.push(std::mem::take(&mut row));
                }
                started = false;
            }
            c => {
                cell.push(c);
                started = true;
            }
        }
    }
    if quoted {
        return Err(format!("a quote opened before line {line} never closes"));
    }
    if started || !cell.is_empty() {
        row.push(cell);
        rows.push(row);
    }
    Ok(rows)
}

/// Writes rows as CSV, quoting cells that need it.
pub fn write(rows: &[Vec<String>], sep: char) -> String {
    let mut out = String::new();
    for row in rows {
        for (i, cell) in row.iter().enumerate() {
            if i > 0 {
                out.push(sep);
            }
            let needs = cell.contains(sep)
                || cell.contains('"')
                || cell.contains('\n')
                || cell.contains('\r')
                || cell.starts_with(' ')
                || cell.ends_with(' ');
            if needs {
                out.push('"');
                out.push_str(&cell.replace('"', "\"\""));
                out.push('"');
            } else {
                out.push_str(cell);
            }
        }
        out.push_str("\r\n");
    }
    out
}

// ------------------------------------------------------------------------- cells

/// A field's value as a cell's text.
pub fn cell_of(v: Option<&Value>) -> String {
    match v {
        None => String::new(),
        Some(Value::String(s)) => s.clone(),
        Some(Value::Number(n)) => n.to_string(),
        Some(Value::Bool(b)) => b.to_string(),
        Some(Value::Null) => "null".into(),
        Some(v) => serde_json::to_string(v).unwrap_or_default(),
    }
}

/// A number from a cell, also with a comma for the decimal mark.
fn number(cell: &str) -> Option<f64> {
    let t = cell.trim();
    t.parse::<f64>()
        .ok()
        .or_else(|| {
            (t.matches(',').count() == 1 && !t.contains('.'))
                .then(|| t.replace(',', ".").parse::<f64>().ok())
                .flatten()
        })
        .filter(|f| f.is_finite())
}

/// A JSON number, whole when it is whole and `whole` asks for it.
pub fn json_number(f: f64, whole: bool) -> Value {
    if whole && f.fract() == 0.0 && f.abs() < 9.0e15 {
        Value::Number(Number::from(f as i64))
    } else {
        Number::from_f64((f * 1.0e6).round() / 1.0e6).map_or(Value::Null, Value::Number)
    }
}

fn is_whole(v: &Value) -> bool {
    matches!(v, Value::Number(n) if n.is_i64() || n.is_u64())
}

/// A cell's text as a field's value, read as the type the field has now (`like`). An empty cell
/// is no value. A cell that can't be read as that type is an error.
pub fn value_of(cell: &str, like: Option<&Value>) -> Result<Option<Value>, String> {
    if cell.is_empty() {
        return Ok(None);
    }
    let guess = || -> Value {
        let t = cell.trim();
        if let Some(f) = number(t).filter(|_| t.parse::<f64>().is_ok()) {
            return json_number(f, !t.contains('.') && !t.contains('e'));
        }
        if (t.starts_with('[') || t.starts_with('{') || t == "true" || t == "false" || t == "null")
            && let Ok(v) = serde_json::from_str::<Value>(t)
        {
            return v;
        }
        Value::String(cell.to_string())
    };
    Ok(Some(match like {
        None | Some(Value::Null) => guess(),
        Some(Value::String(_)) => Value::String(cell.to_string()),
        Some(n @ Value::Number(_)) => {
            let f = number(cell).ok_or_else(|| format!("\"{cell}\" is not a number"))?;
            json_number(f, is_whole(n))
        }
        Some(Value::Bool(_)) => match cell.trim().to_lowercase().as_str() {
            "true" | "yes" | "1" | "sann" | "ja" => Value::Bool(true),
            "false" | "no" | "0" | "usann" | "nei" => Value::Bool(false),
            _ => return Err(format!("\"{cell}\" is not true or false")),
        },
        Some(Value::Array(_) | Value::Object(_)) => serde_json::from_str::<Value>(cell.trim())
            .map_err(|e| format!("\"{cell}\" is not a list or object: {e}"))?,
    }))
}

/// The same value, numbers compared by size (so 12 and 12.0 are one value).
pub fn same(a: Option<&Value>, b: Option<&Value>) -> bool {
    match (a, b) {
        (Some(Value::Number(x)), Some(Value::Number(y))) => x.as_f64() == y.as_f64(),
        _ => a == b,
    }
}

// ------------------------------------------------------------------------- export

/// The columns a sheet of these records has: `id`, `name` when there is one, the given order,
/// then every other field by name.
pub fn columns<'a>(
    rows: impl Iterator<Item = &'a Map<String, Value>>,
    first: &[String],
) -> Vec<String> {
    let mut all = std::collections::BTreeSet::new();
    for r in rows {
        all.extend(r.keys().cloned());
    }
    all.remove("id");
    all.remove("kind");
    let mut out = vec!["id".to_string()];
    for c in ["name", "title"]
        .iter()
        .map(|s| s.to_string())
        .chain(first.iter().cloned())
    {
        if all.remove(&c) {
            out.push(c);
        }
    }
    out.extend(all);
    out
}

/// A field's value as a cell, numbers with a decimal comma when `comma` asks for one.
pub fn cell_in(v: Option<&Value>, comma: bool) -> String {
    match v {
        Some(Value::Number(n)) if comma => n.to_string().replace('.', ","),
        v => cell_of(v),
    }
}

/// The records as a sheet under these columns (numbers with a decimal comma when `comma`).
pub fn sheet(rows: &Rows, cols: &[String], comma: bool) -> Vec<Vec<String>> {
    let mut out = vec![cols.to_vec()];
    for (id, data) in rows {
        out.push(
            cols.iter()
                .map(|c| {
                    if c == "id" {
                        id.clone()
                    } else {
                        cell_in(data.get(c), comma)
                    }
                })
                .collect(),
        );
    }
    out
}

// ------------------------------------------------------------------------- merge

/// What happens to one cell of a sheet that comes back.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fate {
    /// The sheet changed it: the editor takes the sheet's value.
    Apply,
    /// Both changed it, differently: someone decides.
    Conflict,
}

/// One cell that differs between the sheet and the editor.
#[derive(Debug, Clone, PartialEq)]
pub struct Cell {
    pub id: String,
    pub field: String,
    /// At export (None: no base, or the field was left out then).
    pub base: Option<Value>,
    /// In the editor now.
    pub ours: Option<Value>,
    /// In the sheet.
    pub theirs: Option<Value>,
    pub fate: Fate,
}

/// What a sheet coming back changes.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct Merge {
    pub cells: Vec<Cell>,
    /// Rows whose id no record has: new records with the sheet's filled cells.
    pub new: Vec<(String, Map<String, Value>)>,
    /// Cells changed only in the editor since the export, which stay as the editor has them.
    pub kept: usize,
    /// Cells the sheet left as they were.
    pub same: usize,
    /// Cells that can't be read, as "id.field: why".
    pub errors: Vec<String>,
    /// Columns the records don't have yet (they become new fields).
    pub new_columns: Vec<String>,
    /// Rows with no id, or an id twice.
    pub skipped_rows: usize,
}

/// Weighs a sheet against the editor's records (`ours`, with unsaved edits) and the records at
/// export (`base`, if the sheet was exported from here). Rows the sheet lacks and columns it
/// lacks are left alone: a sheet never deletes a record.
pub fn merge(table: &[Vec<String>], ours: &Rows, base: Option<&Rows>) -> Result<Merge, String> {
    let Some((head, body)) = table.split_first() else {
        return Err("the sheet is empty".into());
    };
    let head: Vec<String> = head.iter().map(|h| h.trim().to_string()).collect();
    let Some(id_col) = head
        .iter()
        .position(|h| h.eq_ignore_ascii_case("id") || h.eq_ignore_ascii_case("name_id"))
    else {
        return Err("the sheet has no \"id\" column".into());
    };
    let mut m = Merge::default();
    let known: std::collections::BTreeSet<&String> = ours.values().flat_map(|r| r.keys()).collect();
    for (i, h) in head.iter().enumerate() {
        if i != id_col && !h.is_empty() && !known.contains(h) {
            m.new_columns.push(h.clone());
        }
    }
    let mut seen = std::collections::BTreeSet::new();
    for row in body {
        let id = row.get(id_col).map(|s| s.trim()).unwrap_or("");
        if id.is_empty() || !seen.insert(id.to_string()) {
            if row.iter().any(|c| !c.is_empty()) {
                m.skipped_rows += 1;
            }
            continue;
        }
        let mine = ours.get(id);
        let was = base.and_then(|b| b.get(id));
        let mut fresh = Map::new();
        for (i, field) in head.iter().enumerate() {
            if i == id_col || field.is_empty() {
                continue;
            }
            let text = row.get(i).map(String::as_str).unwrap_or("");
            let now = mine.and_then(|r| r.get(field));
            let then = was.and_then(|r| r.get(field));
            let like = now
                .or(then)
                .or_else(|| ours.values().find_map(|r| r.get(field)));
            let theirs = match value_of(text, like) {
                Ok(v) => v,
                Err(e) => {
                    m.errors.push(format!("{id}.{field}: {e}"));
                    continue;
                }
            };
            if mine.is_none() {
                if let Some(v) = theirs {
                    fresh.insert(field.clone(), v);
                }
                continue;
            }
            let fate = match (base, was) {
                // Exported from here: three ways.
                (Some(_), Some(_)) => {
                    let sheet_changed = !same(theirs.as_ref(), then);
                    let we_changed = !same(now, then);
                    match (sheet_changed, we_changed) {
                        (false, true) => {
                            m.kept += 1;
                            continue;
                        }
                        (false, false) => {
                            m.same += 1;
                            continue;
                        }
                        (true, false) => Fate::Apply,
                        (true, true) if same(theirs.as_ref(), now) => {
                            m.same += 1;
                            continue;
                        }
                        (true, true) => Fate::Conflict,
                    }
                }
                // No base for this row: filled cells that differ apply.
                _ => {
                    if theirs.is_none() || same(theirs.as_ref(), now) {
                        m.same += 1;
                        continue;
                    }
                    Fate::Apply
                }
            };
            m.cells.push(Cell {
                id: id.to_string(),
                field: field.clone(),
                base: then.cloned(),
                ours: now.cloned(),
                theirs,
                fate,
            });
        }
        if mine.is_none() {
            m.new.push((id.to_string(), fresh));
        }
    }
    Ok(m)
}

// ------------------------------------------------------------------------- bulk

/// A change made to one field of many records at once.
#[derive(Debug, Clone, PartialEq)]
pub enum Op {
    /// Set it to this value.
    Set(Value),
    /// Add this to a number.
    Add(f64),
    /// Multiply a number by this (1.1 is +10%).
    Mul(f64),
    /// Leave the field out.
    Remove,
}

/// The field's value after the operation: None when it doesn't change, Some(None) when it is
/// removed. Add and Mul pass over values that aren't numbers. `whole` rounds results of whole
/// numbers to whole numbers.
pub fn apply(op: &Op, v: Option<&Value>, whole: bool) -> Option<Option<Value>> {
    let new = match op {
        Op::Set(x) => Some(x.clone()),
        Op::Remove => None,
        Op::Add(d) | Op::Mul(d) => {
            let old = v?.as_f64()?;
            let f = if matches!(op, Op::Add(_)) {
                old + d
            } else {
                old * d
            };
            let keep_whole = whole && v.is_some_and(is_whole);
            Some(json_number(
                if keep_whole { f.round() } else { f },
                keep_whole,
            ))
        }
    };
    (!same(new.as_ref(), v)).then_some(new)
}

/// Sum, mean, least and most of the numbers among these values, and how many there were.
pub fn stats<'a>(values: impl Iterator<Item = &'a Value>) -> Option<(f64, f64, f64, f64, usize)> {
    let nums: Vec<f64> = values.filter_map(Value::as_f64).collect();
    if nums.is_empty() {
        return None;
    }
    let sum: f64 = nums.iter().sum();
    let lo = nums.iter().copied().fold(f64::INFINITY, f64::min);
    let hi = nums.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    Some((sum, sum / nums.len() as f64, lo, hi, nums.len()))
}

// ------------------------------------------------------------------------- queries

/// Whether a record matches a search. Words are matched in the id, name and text fields; a
/// word like `damage>=10`, `rarity=rare`, `skill!=blade`, `has:effect` or `no:look` tests one
/// field (`=` is "contains" for text and "equals" for numbers). Every word must match.
pub fn matches(id: &str, data: &Map<String, Value>, search: &str) -> bool {
    search
        .split_whitespace()
        .all(|word| word_matches(id, data, word))
}

/// The field tests a search holds, for the table to say what it filters.
pub fn is_query(word: &str) -> bool {
    word.starts_with("has:") || word.starts_with("no:") || split_test(word).is_some()
}

fn split_test(word: &str) -> Option<(&str, &str, &str)> {
    for op in [">=", "<=", "!=", ">", "<", "="] {
        if let Some(i) = word.find(op) {
            let (f, rest) = word.split_at(i);
            let v = &rest[op.len()..];
            if !f.is_empty() && f.chars().all(|c| c.is_alphanumeric() || c == '_') {
                return Some((f, op, v));
            }
        }
    }
    None
}

fn word_matches(id: &str, data: &Map<String, Value>, word: &str) -> bool {
    let lower = word.to_lowercase();
    if let Some(f) = lower.strip_prefix("has:") {
        return data.contains_key(f);
    }
    if let Some(f) = lower.strip_prefix("no:") {
        return !data.contains_key(f);
    }
    if let Some((field, op, want)) = split_test(&lower) {
        let have = if field == "id" {
            Some(Value::String(id.to_string()))
        } else {
            data.get(field).cloned()
        };
        let Some(have) = have else {
            return op == "!=";
        };
        if let (Some(a), Some(b)) = (have.as_f64(), number(want)) {
            return match op {
                ">=" => a >= b,
                "<=" => a <= b,
                ">" => a > b,
                "<" => a < b,
                "!=" => a != b,
                _ => a == b,
            };
        }
        let text = cell_of(Some(&have)).to_lowercase();
        return match op {
            "=" => text.contains(want),
            "!=" => !text.contains(want),
            ">=" => text.as_str() >= want,
            "<=" => text.as_str() <= want,
            ">" => text.as_str() > want,
            _ => text.as_str() < want,
        };
    }
    id.to_lowercase().contains(&lower)
        || data.values().any(|v| match v {
            Value::String(x) => x.to_lowercase().contains(&lower),
            _ => false,
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn rows(v: Value) -> Rows {
        v.as_object()
            .unwrap()
            .iter()
            .map(|(k, v)| (k.clone(), v.as_object().unwrap().clone()))
            .collect()
    }

    #[test]
    fn csv_round_trips_quotes_separators_and_line_breaks() {
        let t = vec![
            vec!["id".to_string(), "note".into(), "tags".into()],
            vec![
                "a".into(),
                "says \"hi\", then\nleaves".into(),
                "[\"x\",\"y\"]".into(),
            ],
            vec!["b".into(), String::new(), " padded ".into()],
        ];
        for sep in [',', ';', '\t'] {
            let text = write(&t, sep);
            assert_eq!(detect_separator(&text), sep);
            assert_eq!(read(&text, sep).unwrap(), t);
        }
        // Excel's byte order mark and a last line without a break.
        assert_eq!(
            read("\u{feff}id;n\nx;1,5", ';').unwrap(),
            vec![
                vec!["id".to_string(), "n".into()],
                vec!["x".into(), "1,5".into()]
            ]
        );
        assert!(read("id,\"open", ',').is_err());
    }

    #[test]
    fn a_sheet_with_decimal_commas_reads_back_the_same() {
        let r = rows(
            json!({"arrow": {"name": "Arrow", "weight_kg": 0.05, "stack": 999, "slots": ["quiver"]}}),
        );
        let cols = columns(r.values(), &[]);
        assert_eq!(cols, ["id", "name", "slots", "stack", "weight_kg"]);
        let text = write(&sheet(&r, &cols, true), ';');
        assert!(text.contains("0,05"), "{text}");
        let m = merge(&read(&text, detect_separator(&text)).unwrap(), &r, Some(&r)).unwrap();
        assert!(m.cells.is_empty() && m.errors.is_empty(), "{m:?}");
        assert_eq!(m.same, 4);
    }

    #[test]
    fn cells_read_back_as_the_fields_type() {
        let n = json!(12);
        assert_eq!(value_of("15", Some(&n)).unwrap(), Some(json!(15)));
        assert_eq!(
            value_of("1,5", Some(&json!(0.5))).unwrap(),
            Some(json!(1.5))
        );
        assert!(value_of("lots", Some(&n)).is_err());
        assert_eq!(
            value_of("12", Some(&json!("x"))).unwrap(),
            Some(json!("12"))
        );
        assert_eq!(
            value_of("ja", Some(&json!(false))).unwrap(),
            Some(json!(true))
        );
        assert_eq!(
            value_of("[1,2]", Some(&json!([]))).unwrap(),
            Some(json!([1, 2]))
        );
        assert_eq!(value_of("", Some(&n)).unwrap(), None);
        assert_eq!(value_of("0.25", None).unwrap(), Some(json!(0.25)));
        assert_eq!(value_of("Rare", None).unwrap(), Some(json!("Rare")));
        for v in [
            json!(3),
            json!(0.05),
            json!("a, b"),
            json!(true),
            json!([1, {"a": 2}]),
        ] {
            assert_eq!(value_of(&cell_of(Some(&v)), Some(&v)).unwrap(), Some(v));
        }
    }

    #[test]
    fn a_sheet_that_comes_back_merges_three_ways() {
        let base = rows(json!({
            "axe": {"name": "Axe", "damage": 10, "rarity": "Common"},
            "bow": {"name": "Bow", "damage": 8, "note": "old"},
            "saw": {"name": "Saw", "damage": 3},
        }));
        // Since the export the editor made the axe stronger and the saw rarer.
        let ours = rows(json!({
            "axe": {"name": "Axe", "damage": 14, "rarity": "Common"},
            "bow": {"name": "Bow", "damage": 8, "note": "old"},
            "saw": {"name": "Saw", "damage": 3, "rarity": "Rare"},
        }));
        let table = read(
            "id,name,damage,rarity,note,weight\r\n\
             axe,Axe,12,Common,,\r\n\
             bow,Long bow,8,,,1.5\r\n\
             saw,Saw,3,,,\r\n\
             net,Net,,Common,,2\r\n\
             ,,,,,\r\n",
            ',',
        )
        .unwrap();
        let m = merge(&table, &ours, Some(&base)).unwrap();
        let got: Vec<(&str, &str, Fate)> = m
            .cells
            .iter()
            .map(|c| (c.id.as_str(), c.field.as_str(), c.fate))
            .collect();
        assert_eq!(
            got,
            vec![
                // Both changed the axe's damage: a conflict.
                ("axe", "damage", Fate::Conflict),
                // Only the sheet renamed the bow, cleared its note and gave it a weight.
                ("bow", "name", Fate::Apply),
                ("bow", "note", Fate::Apply),
                ("bow", "weight", Fate::Apply),
            ]
        );
        assert_eq!(m.cells[2].theirs, None);
        // The saw's rarity is the editor's own change: kept.
        assert_eq!(m.kept, 1);
        assert_eq!(
            m.new,
            vec![(
                "net".to_string(),
                rows(json!({"n": {"name": "Net", "rarity": "Common", "weight": 2}}))
                    .remove("n")
                    .unwrap()
            )]
        );
        assert_eq!(m.new_columns, vec!["weight".to_string()]);
        assert_eq!(m.skipped_rows, 0);

        // Without a base, filled cells that differ apply and empty ones change nothing.
        let m = merge(&table, &ours, None).unwrap();
        let got: Vec<(&str, &str)> = m
            .cells
            .iter()
            .map(|c| (c.id.as_str(), c.field.as_str()))
            .collect();
        assert_eq!(
            got,
            vec![("axe", "damage"), ("bow", "name"), ("bow", "weight")]
        );
        assert!(m.cells.iter().all(|c| c.fate == Fate::Apply));
        assert!(merge(&[vec!["name".into()]], &ours, None).is_err());
    }

    #[test]
    fn bulk_operations_and_queries() {
        assert_eq!(
            apply(&Op::Add(3.0), Some(&json!(10)), true),
            Some(Some(json!(13)))
        );
        assert_eq!(
            apply(&Op::Mul(1.15), Some(&json!(10)), true),
            Some(Some(json!(12)))
        );
        assert_eq!(
            apply(&Op::Mul(1.15), Some(&json!(10)), false),
            Some(Some(json!(11.5)))
        );
        assert_eq!(
            apply(&Op::Mul(1.5), Some(&json!(0.5)), true),
            Some(Some(json!(0.75)))
        );
        assert_eq!(apply(&Op::Add(1.0), Some(&json!("x")), true), None);
        assert_eq!(apply(&Op::Add(1.0), None, true), None);
        assert_eq!(
            apply(&Op::Set(json!("Rare")), None, true),
            Some(Some(json!("Rare")))
        );
        assert_eq!(apply(&Op::Set(json!(2)), Some(&json!(2.0)), true), None);
        assert_eq!(apply(&Op::Remove, Some(&json!(1)), true), Some(None));
        assert_eq!(
            stats([json!(2), json!("x"), json!(4)].iter()),
            Some((6.0, 3.0, 2.0, 4.0, 2))
        );

        let d = json!({"name": "Hatchet", "damage": 9, "skill": "axes", "rarity": "Common"});
        let d = d.as_object().unwrap();
        assert!(matches("hatchet", d, "damage>=9 skill=axe"));
        assert!(!matches("hatchet", d, "damage>9"));
        assert!(matches("hatchet", d, "has:skill rarity!=rare"));
        assert!(!matches("hatchet", d, "has:effect"));
        assert!(matches("hatchet", d, "no:effect") && !matches("hatchet", d, "no:skill"));
        assert!(matches("hatchet", d, "hatch"));
        assert!(matches("hatchet", d, "id=hat"));
        assert!(!matches("hatchet", d, "armour>1"));
        assert!(is_query("damage>=9") && is_query("has:x") && !is_query("axe"));
    }
}
