//! The continent's source file (`<assets>/world/continent/continent.json`, engine_continent's
//! [`ContinentSpec`]) as the World map view edits it: regions (seed points and their land),
//! places, roads and rivers in map pixels, the water mask, and each region's levels and danger
//! as the wiki gives them (`wiki/src/world/regions/<page>.md`: "Levels: 1 to 12",
//! "Danger: 2/5").
//!
//! Saving rewrites only the lines of the regions and places that changed, and in those lines
//! only the changed fields' values: the rest of the file stays byte for byte (its comments of
//! key order and number spelling are the Planets thread's).

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use engine_continent::spec::{ContinentSpec, RegionSpec};
use serde_json::Value;

use crate::ojson::{self, OJson};

/// Where the continent's files are.
pub fn dir(asset_root: &Path) -> PathBuf {
    asset_root.join("world/continent")
}

/// The loaded file: its text (for byte-exact saves), the spec and the water mask.
#[derive(Debug, Clone, Default)]
pub struct Source {
    pub path: PathBuf,
    pub text: String,
    pub spec: ContinentSpec,
    /// One byte a map pixel: 0 land, 1 sea, 2 inland water.
    pub water: Vec<u8>,
    /// The dryness map the bake reads (its own size).
    pub dry: Option<image::GrayImage>,
}

impl Source {
    pub fn load(dir: &Path) -> Result<Self, String> {
        let path = dir.join("continent.json");
        let text =
            std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        let spec: ContinentSpec = serde_json::from_str(&text).map_err(|e| e.to_string())?;
        let water = image::open(dir.join(&spec.water_mask))
            .map(|i| i.into_luma8().into_raw())
            .unwrap_or_default();
        let dry = image::open(dir.join(&spec.dry_map))
            .ok()
            .map(|i| i.into_luma8());
        Ok(Self {
            path,
            text,
            spec,
            water,
            dry,
        })
    }

    /// The water and dryness masks as the bake takes them (None when one is missing).
    pub fn masks(&self) -> Option<(image::GrayImage, image::GrayImage)> {
        let [w, h] = self.spec.size_px;
        Some((
            image::GrayImage::from_raw(w, h, self.water.clone())?,
            self.dry.clone()?,
        ))
    }

    /// Water at a map pixel (0 land).
    pub fn water_at(&self, px: [f64; 2]) -> u8 {
        let [w, h] = self.spec.size_px;
        let (x, y) = (px[0].floor(), px[1].floor());
        if x < 0.0 || y < 0.0 || x >= f64::from(w) || y >= f64::from(h) {
            return 1;
        }
        self.water
            .get(y as usize * w as usize + x as usize)
            .copied()
            .unwrap_or(0)
    }
}

/// The region a map pixel belongs to: its nearest seed's (the bake's rule, without the soft
/// borders). Index into `regions`.
pub fn region_at(regions: &[RegionSpec], px: [f64; 2]) -> Option<usize> {
    let mut best: Option<(f64, usize)> = None;
    for (i, r) in regions.iter().enumerate() {
        for s in &r.seeds {
            let d = (s[0] - px[0]).powi(2) + (s[1] - px[1]).powi(2);
            if best.is_none_or(|b| d < b.0) {
                best = Some((d, i));
            }
        }
    }
    best.map(|b| b.1)
}

/// Each cell's region on a `w`×`h` grid over the map (255 for water or none).
pub fn region_grid(src: &Source, regions: &[RegionSpec], w: usize, h: usize) -> Vec<u8> {
    let [mw, mh] = src.spec.size_px;
    let (sx, sy) = (f64::from(mw) / w as f64, f64::from(mh) / h as f64);
    let mut out = vec![255u8; w * h];
    for y in 0..h {
        for x in 0..w {
            let px = [(x as f64 + 0.5) * sx, (y as f64 + 0.5) * sy];
            if src.water_at(px) != 0 {
                continue;
            }
            if let Some(i) = region_at(regions, px) {
                out[y * w + x] = i.min(254) as u8;
            }
        }
    }
    out
}

/// A region's levels and danger as the wiki says.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct WikiRegion {
    pub page: String,
    pub levels: Option<(u32, u32)>,
    /// Out of 5.
    pub danger: Option<u32>,
}

/// The wiki page a region is described on: its region place's `page`, else its name as a
/// slug ("The Bell Foothills" → "world/regions/the-bell-foothills.md").
pub fn page_of(spec: &ContinentSpec, r: &RegionSpec) -> String {
    spec.places
        .iter()
        .find(|p| p.id == r.id && !p.page.is_empty())
        .map(|p| p.page.clone())
        .unwrap_or_else(|| {
            let slug: String = r
                .name
                .to_lowercase()
                .chars()
                .map(|c| if c.is_alphanumeric() { c } else { '-' })
                .collect();
            format!("world/regions/{slug}.md")
        })
}

/// "Levels: 1 to 12" and "Danger: 2/5" from a wiki page's text.
pub fn read_wiki(page: &str, text: &str) -> WikiRegion {
    let mut out = WikiRegion {
        page: page.to_string(),
        ..Default::default()
    };
    for line in text.lines() {
        let l = line.trim();
        if let Some(v) = l.strip_prefix("Levels:") {
            let nums: Vec<u32> = v
                .split(|c: char| !c.is_ascii_digit())
                .filter_map(|n| n.parse().ok())
                .collect();
            if let [a, b, ..] = nums[..] {
                out.levels = Some((a, b));
            }
        } else if let Some(v) = l.strip_prefix("Danger:") {
            out.danger = v
                .trim()
                .split('/')
                .next()
                .and_then(|n| n.trim().parse().ok());
        }
    }
    out
}

/// Every region's wiki entry, by region id.
pub fn wiki_regions(wiki_src: &Path, spec: &ContinentSpec) -> BTreeMap<String, WikiRegion> {
    spec.regions
        .iter()
        .map(|r| {
            let page = page_of(spec, r);
            let text = std::fs::read_to_string(wiki_src.join(&page)).unwrap_or_default();
            (r.id.clone(), read_wiki(&page, &text))
        })
        .collect()
}

/// The extent of the JSON value that starts at `s[at..]` (a number, string, array or object).
fn value_end(s: &str, at: usize) -> Option<usize> {
    let b = s.as_bytes();
    let mut depth = 0i32;
    let mut in_str = false;
    let mut esc = false;
    let mut i = at;
    while i < b.len() {
        let c = b[i];
        if in_str {
            if esc {
                esc = false;
            } else if c == b'\\' {
                esc = true;
            } else if c == b'"' {
                in_str = false;
                if depth == 0 {
                    return Some(i + 1);
                }
            }
        } else {
            match c {
                b'"' => in_str = true,
                b'[' | b'{' => depth += 1,
                b']' | b'}' => {
                    if depth == 0 {
                        return Some(i);
                    }
                    depth -= 1;
                    if depth == 0 {
                        return Some(i + 1);
                    }
                }
                b',' if depth == 0 => return Some(i),
                _ => {}
            }
        }
        i += 1;
    }
    None
}

/// A number as the file writes them: whole numbers bare, others to 2 decimals.
pub fn num(v: f64) -> String {
    let r = (v * 100.0).round() / 100.0;
    if r.fract() == 0.0 {
        format!("{}", r as i64)
    } else {
        format!("{r}")
    }
}

/// A value in the file's one-line style: `[[614.4, 174.08], [520, 60]]`.
pub fn compact(v: &Value) -> String {
    match v {
        Value::Number(n) => n.as_f64().map_or_else(|| n.to_string(), num),
        Value::Array(a) => format!("[{}]", a.iter().map(compact).collect::<Vec<_>>().join(", ")),
        Value::Object(m) => format!(
            "{{{}}}",
            m.iter()
                .map(|(k, v)| format!("{}: {}", Value::String(k.clone()), compact(v)))
                .collect::<Vec<_>>()
                .join(", ")
        ),
        other => other.to_string(),
    }
}

/// Where `"key":` starts as a field of the line's own object (not inside a nested one).
fn top_level_key(line: &str, key: &str) -> Option<usize> {
    let pat = format!("\"{key}\":");
    let b = line.as_bytes();
    let (mut depth, mut in_str, mut esc) = (0i32, false, false);
    for (i, &c) in b.iter().enumerate() {
        if in_str {
            if esc {
                esc = false;
            } else if c == b'\\' {
                esc = true;
            } else if c == b'"' {
                in_str = false;
            }
            continue;
        }
        match c {
            b'"' => {
                if depth == 1 && line[i..].starts_with(&pat) {
                    return Some(i);
                }
                in_str = true;
            }
            b'{' | b'[' => depth += 1,
            b'}' | b']' => depth -= 1,
            _ => {}
        }
    }
    None
}

/// `line` with field `key` set to `value` (the value text replaced in place), or with
/// `"key": value` added before the closing brace when it has none. Only the line's own
/// fields count: a nested object's key of the same name is left alone.
pub fn set_in_line(line: &str, key: &str, value: &str) -> Option<String> {
    if let Some(k) = top_level_key(line, key) {
        let mut at = k + key.len() + 3;
        while line[at..].starts_with(' ') {
            at += 1;
        }
        let end = value_end(line, at)?;
        return Some(format!("{}{value}{}", &line[..at], &line[end..]));
    }
    let close = line.rfind('}')?;
    Some(format!(
        "{}, \"{key}\": {value}{}",
        line[..close].trim_end(),
        &line[close..]
    ))
}

/// A section, a record id and its changed fields (name, compact value).
type Change = (&'static str, String, Vec<(String, String)>);

/// The changed fields of each record of a section, matched by id.
fn section_changes<T: serde::Serialize>(
    section: &'static str,
    saved: &[T],
    now: &[T],
    id: impl Fn(&T) -> &str,
    out: &mut Vec<Change>,
) -> Result<(), String> {
    for r in now {
        let Some(old) = saved.iter().find(|o| id(o) == id(r)) else {
            continue;
        };
        let (a, b) = (
            serde_json::to_value(old).map_err(|e| e.to_string())?,
            serde_json::to_value(r).map_err(|e| e.to_string())?,
        );
        let fields = diff(&a, &b);
        if !fields.is_empty() {
            out.push((section, id(r).to_string(), fields));
        }
    }
    Ok(())
}

/// The file with each changed region's, place's, road's and river's line rewritten (only
/// the fields that differ from `saved`; keys the editor doesn't know stay as they are).
/// Errors name what couldn't be found.
pub fn save_text(text: &str, saved: &ContinentSpec, now: &ContinentSpec) -> Result<String, String> {
    let mut lines: Vec<String> = text.lines().map(str::to_string).collect();
    let mut changes: Vec<Change> = Vec::new();
    section_changes(
        "regions",
        &saved.regions,
        &now.regions,
        |r| &r.id,
        &mut changes,
    )?;
    section_changes(
        "places",
        &saved.places,
        &now.places,
        |r| &r.id,
        &mut changes,
    )?;
    section_changes("roads", &saved.roads, &now.roads, |r| &r.id, &mut changes)?;
    section_changes(
        "rivers",
        &saved.rivers,
        &now.rivers,
        |r| &r.id,
        &mut changes,
    )?;
    for (section, id, fields) in changes {
        if !lines.iter().any(|l| {
            l.trim_start()
                .starts_with(&format!("{{\"id\": {}", Value::String(id.clone())))
        }) {
            // Added since: written whole below.
            continue;
        }
        let start = lines
            .iter()
            .position(|l| l.trim_start().starts_with(&format!("\"{section}\":")))
            .ok_or_else(|| format!("no \"{section}\" in the file"))?;
        let want = format!("{{\"id\": {}", Value::String(id.clone()));
        let i = lines
            .iter()
            .enumerate()
            .skip(start)
            .find(|(_, l)| l.trim_start().starts_with(&want))
            .map(|(i, _)| i)
            .ok_or_else(|| format!("{section} '{id}' isn't on a line of its own"))?;
        let mut line = lines[i].clone();
        for (k, v) in fields {
            line = set_in_line(&line, &k, &v)
                .ok_or_else(|| format!("{section} '{id}': can't set {k}"))?;
        }
        lines[i] = line;
    }
    // Entries added and taken out, a line each.
    adds_and_removals(&mut lines, "regions", &saved.regions, &now.regions, |r| {
        &r.id
    })?;
    adds_and_removals(&mut lines, "places", &saved.places, &now.places, |r| &r.id)?;
    adds_and_removals(&mut lines, "roads", &saved.roads, &now.roads, |r| &r.id)?;
    adds_and_removals(&mut lines, "rivers", &saved.rivers, &now.rivers, |r| &r.id)?;
    let mut out = lines.join("\n");
    if text.ends_with('\n') {
        out.push('\n');
    }
    Ok(out)
}

/// One entry on a line, its keys in the struct's order, as the file writes them:
/// `{"id": "x", "name": "Y", "at": [1, 2]}`. Nulls and empty texts are left out.
pub fn entry_line<T: serde::Serialize>(v: &T) -> Result<String, String> {
    fn one(o: &OJson) -> String {
        match o {
            OJson::Num(t) => t.parse::<f64>().map_or_else(|_| t.clone(), num),
            OJson::Arr(a) => format!("[{}]", a.iter().map(one).collect::<Vec<_>>().join(", ")),
            OJson::Obj(fields) => format!(
                "{{{}}}",
                fields
                    .iter()
                    .filter(|(_, v)| !matches!(v, OJson::Null) && *v != OJson::Str(String::new()))
                    .map(|(k, v)| format!("{}: {}", Value::String(k.clone()), one(v)))
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
            other => other.print(0),
        }
    }
    let text = serde_json::to_string(v).map_err(|e| e.to_string())?;
    Ok(one(&ojson::parse(&text)?))
}

/// Writes the entries of `now` that `saved` hasn't at the end of `section` and takes out the
/// lines of those `now` hasn't, keeping the list's commas right.
fn adds_and_removals<T: serde::Serialize>(
    lines: &mut Vec<String>,
    section: &str,
    saved: &[T],
    now: &[T],
    id: impl Fn(&T) -> &str,
) -> Result<(), String> {
    let line_of = |lines: &[String], key: &str| {
        let want = format!("{{\"id\": {}", Value::String(key.to_string()));
        lines.iter().position(|l| l.trim_start().starts_with(&want))
    };
    for old in saved {
        if now.iter().any(|n| id(n) == id(old)) {
            continue;
        }
        let Some(i) = line_of(lines, id(old)) else {
            return Err(format!(
                "{section} '{}' isn't on a line of its own",
                id(old)
            ));
        };
        let was_last = !lines[i].trim_end().ends_with(',');
        lines.remove(i);
        if was_last && i > 0 && lines[i - 1].trim_start().starts_with('{') {
            let l = lines[i - 1].trim_end().trim_end_matches(',').to_string();
            lines[i - 1] = l;
        }
    }
    let added: Vec<&T> = now
        .iter()
        .filter(|n| !saved.iter().any(|o| id(o) == id(n)))
        .collect();
    if added.is_empty() {
        return Ok(());
    }
    let start = lines
        .iter()
        .position(|l| l.trim_start().starts_with(&format!("\"{section}\":")))
        .ok_or_else(|| format!("no \"{section}\" in the file"))?;
    let end = (start + 1..lines.len())
        .find(|&i| lines[i].trim_start().starts_with(']'))
        .ok_or_else(|| format!("\"{section}\" has no end"))?;
    let indent = if end > start + 1 {
        let l = &lines[end - 1];
        l[..l.len() - l.trim_start().len()].to_string()
    } else {
        "    ".to_string()
    };
    if end > start + 1 && !lines[end - 1].trim_end().ends_with(',') {
        lines[end - 1].push(',');
    }
    let n = added.len();
    for (k, a) in added.into_iter().enumerate() {
        let comma = if k + 1 < n { "," } else { "" };
        lines.insert(end + k, format!("{indent}{}{comma}", entry_line(a)?));
    }
    Ok(())
}

/// Move a place, and every road and river point that sat exactly on it with it (roads name
/// their towns by repeating their coordinates). Returns how many line points moved.
pub fn move_place(spec: &mut ContinentSpec, place: usize, to: [f64; 2]) -> usize {
    let Some(p) = spec.places.get_mut(place) else {
        return 0;
    };
    let from = std::mem::replace(&mut p.at, to);
    let mut n = 0;
    for l in spec.roads.iter_mut().chain(spec.rivers.iter_mut()) {
        for q in &mut l.points {
            if (q[0] - from[0]).abs() < 1e-6 && (q[1] - from[1]).abs() < 1e-6 {
                *q = to;
                n += 1;
            }
        }
    }
    n
}

/// The top-level fields of `b` that differ from `a`, as compact values.
fn diff(a: &Value, b: &Value) -> Vec<(String, String)> {
    let (Some(a), Some(b)) = (a.as_object(), b.as_object()) else {
        return Vec::new();
    };
    b.iter()
        .filter(|(k, v)| a.get(*k) != Some(*v))
        .map(|(k, v)| (k.clone(), compact(v)))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const FILE: &str = r#"{
  "name": "test",
  "size_px": [4, 2],
  "m_per_px": 100,
  "regions": [
    {"id": "valley", "name": "The Valley", "seeds": [[1, 1]], "base_m": 60, "forest": 0.5},
    {"id": "hills", "name": "The Hills", "seeds": [[3.5, 0.5], [3, 1.5]], "base_m": 240, "ground": {"forest": 9, "tint": [1, 2, 3]}}
  ],
  "places": [
    {"id": "valley", "name": "The Valley", "kind": "region", "at": [1, 1], "page": "world/regions/the-valley.md"},
    {"id": "mill", "name": "The Mill", "kind": "dungeon", "at": [2.5, 1.25], "note": "keep, this"}
  ],
  "roads": [
    {"id": "road", "name": "The Road", "points": [[1, 1], [2.5, 1.25], [3, 0.5]], "surface": {"layer": "dirt"}}
  ]
}
"#;

    #[test]
    fn saves_touch_only_the_changed_values() {
        let saved: ContinentSpec = serde_json::from_str(FILE).unwrap();
        let mut now = saved.clone();
        now.regions[1].seeds[0] = [3.25, 0.75];
        now.regions[1].forest = 0.3;
        // The mill moves and takes the road's point on it along.
        assert_eq!(move_place(&mut now, 1, [2.0, 1.0]), 1);
        assert_eq!(now.roads[0].points[1], [2.0, 1.0]);
        let out = save_text(FILE, &saved, &now).unwrap();
        let lines: Vec<&str> = out.lines().collect();
        assert_eq!(
            lines[6],
            r#"    {"id": "hills", "name": "The Hills", "seeds": [[3.25, 0.75], [3, 1.5]], "base_m": 240, "ground": {"forest": 9, "tint": [1, 2, 3]}, "forest": 0.3}"#
        );
        assert_eq!(
            lines[10],
            r#"    {"id": "mill", "name": "The Mill", "kind": "dungeon", "at": [2, 1], "note": "keep, this"}"#
        );
        // Everything else byte for byte.
        let changed: Vec<usize> = FILE
            .lines()
            .zip(out.lines())
            .enumerate()
            .filter(|(_, (a, b))| a != b)
            .map(|(i, _)| i)
            .collect();
        assert_eq!(changed, [6, 10, 13]);
        assert_eq!(
            lines[13],
            r#"    {"id": "road", "name": "The Road", "points": [[1, 1], [2, 1], [3, 0.5]], "surface": {"layer": "dirt"}}"#
        );
        assert!(out.ends_with("}\n"));
        let back: ContinentSpec = serde_json::from_str(&out).unwrap();
        assert_eq!(back.regions[1].seeds[0], [3.25, 0.75]);
        // Nothing changed: the same text.
        assert_eq!(save_text(FILE, &saved, &saved).unwrap(), FILE);
    }

    #[test]
    fn the_real_file_saves_line_exact() {
        let dir = dir(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets"));
        let Ok(src) = Source::load(&dir) else {
            return;
        };
        assert_eq!(
            save_text(&src.text, &src.spec, &src.spec).unwrap(),
            src.text
        );
        let mut now = src.spec.clone();
        now.regions[0].relief_m += 10.0;
        if let Some(i) = now.places.iter().position(|p| p.id == "halfbell") {
            assert!(move_place(&mut now, i, [640.0, 228.0]) >= 1);
        }
        let out = save_text(&src.text, &src.spec, &now).unwrap();
        let back: ContinentSpec = serde_json::from_str(&out).unwrap();
        assert_eq!(back.regions[0].relief_m, now.regions[0].relief_m);
        let differing = src
            .text
            .lines()
            .zip(out.lines())
            .filter(|(a, b)| a != b)
            .count();
        assert!(differing <= 4, "{differing} lines changed");

        // A place and a road added, a river taken out: the file still reads back the same.
        let mut now = src.spec.clone();
        now.places.push(engine_continent::spec::PlaceSpec {
            id: "new_waystation".into(),
            name: "New waystation".into(),
            kind: "waystation".into(),
            at: [700.5, 300.25],
            pad_m: 60.0,
            ..Default::default()
        });
        now.roads.push(engine_continent::spec::LineSpec {
            id: "new_road".into(),
            name: "The New Road".into(),
            kind: "track".into(),
            points: vec![[700.5, 300.25], [720.0, 310.0]],
            ..Default::default()
        });
        let gone = now.rivers.pop();
        let out = save_text(&src.text, &src.spec, &now).unwrap();
        let back: ContinentSpec = serde_json::from_str(&out).unwrap();
        assert_eq!(back.places.len(), now.places.len());
        assert_eq!(back.places.last().unwrap().at, [700.5, 300.25]);
        assert_eq!(back.roads.last().unwrap().id, "new_road");
        assert_eq!(back.rivers.len(), now.rivers.len());
        assert!(out.contains(
            "{\"id\": \"new_waystation\", \"name\": \"New waystation\", \"kind\": \"waystation\", \"at\": [700.5, 300.25], \"pad_m\": 60}"
        ));
        if let Some(g) = gone {
            assert!(!out.contains(&format!("\"id\": \"{}\"", g.id)));
        }
    }

    #[test]
    fn regions_wiki_and_grid() {
        let spec: ContinentSpec = serde_json::from_str(FILE).unwrap();
        assert_eq!(region_at(&spec.regions, [0.2, 0.2]), Some(0));
        assert_eq!(region_at(&spec.regions, [3.6, 1.8]), Some(1));
        assert_eq!(
            page_of(&spec, &spec.regions[0]),
            "world/regions/the-valley.md"
        );
        assert_eq!(
            page_of(&spec, &spec.regions[1]),
            "world/regions/the-hills.md"
        );
        let w = read_wiki("p", "# The Hills\n\nDanger: 2/5\nLevels: 1 to 12\n");
        assert_eq!((w.levels, w.danger), (Some((1, 12)), Some(2)));
        let src = Source {
            spec,
            water: vec![0, 0, 0, 1, 0, 0, 0, 0],
            ..Default::default()
        };
        assert_eq!(
            region_grid(&src, &src.spec.regions, 4, 2),
            [0, 0, 1, 255, 0, 0, 1, 1]
        );
        assert_eq!(num(614.4), "614.4");
        assert_eq!(num(60.0), "60");
    }
}
