//! JSON that keeps its key order and its numbers as written, so the Records tab can change one
//! field of one record and write the file back with only that line different (serde_json's
//! `Value` sorts keys, which would rewrite every record of a 222-item file). Printed the way
//! Python's `json.dumps(…, indent=1, ensure_ascii=False)` prints, the format of the records
//! that `crates/rpg/data/from_wiki.py` makes; other indents are kept as found.

use serde_json::Value;

#[derive(Debug, Clone, PartialEq)]
pub enum OJson {
    Null,
    Bool(bool),
    /// The number's text, as written.
    Num(String),
    Str(String),
    Arr(Vec<OJson>),
    Obj(Vec<(String, OJson)>),
}

impl OJson {
    pub fn get(&self, key: &str) -> Option<&OJson> {
        match self {
            OJson::Obj(fields) => fields.iter().find(|(k, _)| k == key).map(|(_, v)| v),
            _ => None,
        }
    }

    pub fn get_mut(&mut self, key: &str) -> Option<&mut OJson> {
        match self {
            OJson::Obj(fields) => fields.iter_mut().find(|(k, _)| k == key).map(|(_, v)| v),
            _ => None,
        }
    }

    pub fn as_str(&self) -> Option<&str> {
        match self {
            OJson::Str(s) => Some(s),
            _ => None,
        }
    }

    /// Set `key` in place (keeping its position) or add it at the end.
    pub fn set(&mut self, key: &str, value: OJson) {
        if let OJson::Obj(fields) = self {
            match fields.iter_mut().find(|(k, _)| k == key) {
                Some((_, v)) => *v = value,
                None => fields.push((key.to_string(), value)),
            }
        }
    }

    pub fn remove(&mut self, key: &str) -> Option<OJson> {
        match self {
            OJson::Obj(fields) => {
                let i = fields.iter().position(|(k, _)| k == key)?;
                Some(fields.remove(i).1)
            }
            _ => None,
        }
    }

    /// From serde's value; a number keeps its text when `old` is the same number.
    pub fn from_value(v: &Value, old: Option<&OJson>) -> OJson {
        match v {
            Value::Null => OJson::Null,
            Value::Bool(b) => OJson::Bool(*b),
            Value::Number(n) => {
                if let Some(OJson::Num(text)) = old
                    && serde_json::from_str::<Value>(text).ok().as_ref() == Some(v)
                {
                    return OJson::Num(text.clone());
                }
                OJson::Num(n.to_string())
            }
            Value::String(s) => OJson::Str(s.clone()),
            Value::Array(items) => {
                let olds = match old {
                    Some(OJson::Arr(o)) => o.as_slice(),
                    _ => &[],
                };
                OJson::Arr(
                    items
                        .iter()
                        .enumerate()
                        .map(|(i, x)| OJson::from_value(x, olds.get(i)))
                        .collect(),
                )
            }
            Value::Object(map) => {
                // Keys the old object had keep their places; new ones follow, sorted.
                let mut out: Vec<(String, OJson)> = Vec::new();
                if let Some(OJson::Obj(o)) = old {
                    for (k, ov) in o {
                        if let Some(nv) = map.get(k) {
                            out.push((k.clone(), OJson::from_value(nv, Some(ov))));
                        }
                    }
                }
                for (k, nv) in map {
                    if !out.iter().any(|(ok, _)| ok == k) {
                        out.push((k.clone(), OJson::from_value(nv, None)));
                    }
                }
                OJson::Obj(out)
            }
        }
    }

    pub fn to_value(&self) -> Value {
        match self {
            OJson::Null => Value::Null,
            OJson::Bool(b) => Value::Bool(*b),
            OJson::Num(t) => serde_json::from_str(t).unwrap_or(Value::Null),
            OJson::Str(s) => Value::String(s.clone()),
            OJson::Arr(items) => Value::Array(items.iter().map(OJson::to_value).collect()),
            OJson::Obj(fields) => Value::Object(
                fields
                    .iter()
                    .map(|(k, v)| (k.clone(), v.to_value()))
                    .collect(),
            ),
        }
    }

    /// Printed with `indent` spaces per level, as Python's json.dumps does.
    pub fn print(&self, indent: usize) -> String {
        let mut out = String::new();
        self.write(&mut out, indent, 0);
        out
    }

    fn write(&self, out: &mut String, indent: usize, depth: usize) {
        let pad = |out: &mut String, d: usize| {
            out.push('\n');
            out.extend(std::iter::repeat_n(' ', indent * d));
        };
        match self {
            OJson::Null => out.push_str("null"),
            OJson::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
            OJson::Num(t) => out.push_str(t),
            OJson::Str(s) => out.push_str(&quote(s)),
            OJson::Arr(items) if items.is_empty() => out.push_str("[]"),
            OJson::Obj(fields) if fields.is_empty() => out.push_str("{}"),
            OJson::Arr(items) => {
                out.push('[');
                for (i, item) in items.iter().enumerate() {
                    if i > 0 {
                        out.push(',');
                    }
                    pad(out, depth + 1);
                    item.write(out, indent, depth + 1);
                }
                pad(out, depth);
                out.push(']');
            }
            OJson::Obj(fields) => {
                out.push('{');
                for (i, (k, v)) in fields.iter().enumerate() {
                    if i > 0 {
                        out.push(',');
                    }
                    pad(out, depth + 1);
                    out.push_str(&quote(k));
                    out.push_str(": ");
                    v.write(out, indent, depth + 1);
                }
                pad(out, depth);
                out.push('}');
            }
        }
    }
}

fn quote(s: &str) -> String {
    serde_json::to_string(s).unwrap_or_else(|_| "\"\"".into())
}

/// The indent a file uses (spaces before its second line's first key), 1 when it can't tell.
pub fn indent_of(text: &str) -> usize {
    text.lines()
        .nth(1)
        .map(|l| l.len() - l.trim_start_matches(' ').len())
        .filter(|&n| n > 0)
        .unwrap_or(1)
}

pub fn parse(text: &str) -> Result<OJson, String> {
    let mut p = Parser {
        s: text.as_bytes(),
        i: 0,
    };
    p.ws();
    let v = p.value()?;
    p.ws();
    if p.i != p.s.len() {
        return Err(format!("unexpected text at byte {}", p.i));
    }
    Ok(v)
}

struct Parser<'a> {
    s: &'a [u8],
    i: usize,
}

impl Parser<'_> {
    fn ws(&mut self) {
        while self.i < self.s.len() && matches!(self.s[self.i], b' ' | b'\n' | b'\r' | b'\t') {
            self.i += 1;
        }
    }

    fn err<T>(&self, what: &str) -> Result<T, String> {
        let line = self.s[..self.i.min(self.s.len())]
            .iter()
            .filter(|&&c| c == b'\n')
            .count()
            + 1;
        Err(format!("line {line}: {what}"))
    }

    fn eat(&mut self, c: u8) -> Result<(), String> {
        if self.s.get(self.i) == Some(&c) {
            self.i += 1;
            Ok(())
        } else {
            self.err(&format!("expected '{}'", c as char))
        }
    }

    fn value(&mut self) -> Result<OJson, String> {
        match self.s.get(self.i) {
            Some(b'{') => {
                self.i += 1;
                let mut fields = Vec::new();
                self.ws();
                if self.s.get(self.i) == Some(&b'}') {
                    self.i += 1;
                    return Ok(OJson::Obj(fields));
                }
                loop {
                    self.ws();
                    let k = self.string()?;
                    self.ws();
                    self.eat(b':')?;
                    self.ws();
                    let v = self.value()?;
                    fields.push((k, v));
                    self.ws();
                    match self.s.get(self.i) {
                        Some(b',') => self.i += 1,
                        Some(b'}') => {
                            self.i += 1;
                            return Ok(OJson::Obj(fields));
                        }
                        _ => return self.err("expected ',' or '}'"),
                    }
                }
            }
            Some(b'[') => {
                self.i += 1;
                let mut items = Vec::new();
                self.ws();
                if self.s.get(self.i) == Some(&b']') {
                    self.i += 1;
                    return Ok(OJson::Arr(items));
                }
                loop {
                    self.ws();
                    items.push(self.value()?);
                    self.ws();
                    match self.s.get(self.i) {
                        Some(b',') => self.i += 1,
                        Some(b']') => {
                            self.i += 1;
                            return Ok(OJson::Arr(items));
                        }
                        _ => return self.err("expected ',' or ']'"),
                    }
                }
            }
            Some(b'"') => Ok(OJson::Str(self.string()?)),
            Some(b't') if self.s[self.i..].starts_with(b"true") => {
                self.i += 4;
                Ok(OJson::Bool(true))
            }
            Some(b'f') if self.s[self.i..].starts_with(b"false") => {
                self.i += 5;
                Ok(OJson::Bool(false))
            }
            Some(b'n') if self.s[self.i..].starts_with(b"null") => {
                self.i += 4;
                Ok(OJson::Null)
            }
            Some(c) if *c == b'-' || c.is_ascii_digit() => {
                let start = self.i;
                while self.i < self.s.len()
                    && matches!(
                        self.s[self.i],
                        b'-' | b'+' | b'.' | b'e' | b'E' | b'0'..=b'9'
                    )
                {
                    self.i += 1;
                }
                let t = std::str::from_utf8(&self.s[start..self.i]).unwrap_or("0");
                if serde_json::from_str::<serde_json::Number>(t).is_err() {
                    return self.err(&format!("bad number {t}"));
                }
                Ok(OJson::Num(t.to_string()))
            }
            _ => self.err("expected a value"),
        }
    }

    fn string(&mut self) -> Result<String, String> {
        if self.s.get(self.i) != Some(&b'"') {
            return self.err("expected a string");
        }
        let start = self.i;
        self.i += 1;
        while self.i < self.s.len() {
            match self.s[self.i] {
                b'\\' => self.i += 2,
                b'"' => {
                    self.i += 1;
                    let raw = std::str::from_utf8(&self.s[start..self.i]).unwrap_or("\"\"");
                    return serde_json::from_str::<String>(raw)
                        .or_else(|e| self.err(&e.to_string()));
                }
                _ => self.i += 1,
            }
        }
        self.err("unfinished string")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn the_wiki_records_print_back_byte_for_byte() {
        for name in ["items", "origins", "loot", "skills", "keepsakes"] {
            let path = format!(
                "{}/../../assets/records/rpg/{name}.json",
                env!("CARGO_MANIFEST_DIR")
            );
            let text = std::fs::read_to_string(&path).unwrap();
            let v = parse(&text).unwrap();
            assert_eq!(v.print(indent_of(&text)) + "\n", text, "{name}");
            let serde: Value = serde_json::from_str(&text).unwrap();
            assert_eq!(v.to_value(), serde, "{name}");
        }
    }

    #[test]
    fn changes_keep_order_and_number_text() {
        let mut v = parse(r#"{"b": 1.50, "a": [1, 2], "s": "x\"y"}"#).unwrap();
        let old = v.get("a").cloned();
        v.set("a", OJson::from_value(&json!([1, 3]), old.as_ref()));
        v.set("z", OJson::from_value(&json!({"q": 1, "p": 2}), None));
        let b = v.get("b").cloned();
        v.set("b", OJson::from_value(&json!(1.5), b.as_ref()));
        assert_eq!(
            v.print(1),
            "{\n \"b\": 1.50,\n \"a\": [\n  1,\n  3\n ],\n \"s\": \"x\\\"y\",\n \"z\": {\n  \"p\": 2,\n  \"q\": 1\n }\n}"
        );
        assert!(parse("{\"a\": }").is_err());
    }
}
