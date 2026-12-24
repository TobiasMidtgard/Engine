//! The editor's own glyphs: tools, part categories and views, drawn as single-colour SVGs
//! (names start with `ui_`, so they take the text colour of the button they sit on).

/// Name and the shapes inside a 64 × 64 box: strokes 4.6 wide unless they say otherwise.
const GLYPHS: [(&str, &str); 47] = [
    // Tools.
    (
        "place",
        r#"<path fill="FFF" stroke="none" d="M18 8 L50 34 L35 36.5 L43 53 L35.5 56.5 L28 40 L18 50 Z"/>"#,
    ),
    (
        "move",
        r#"<path d="M32 13V51M13 32H51"/><path fill="FFF" stroke="none" d="M32 3 L40 15 H24 Z M32 61 L24 49 H40 Z M3 32 L15 24 V40 Z M61 32 L49 40 V24 Z"/>"#,
    ),
    (
        "turn",
        r#"<path d="M50.5 22 A21 21 0 1 0 53 34"/><path fill="FFF" stroke="none" d="M58 10 L55 29 L38 21 Z"/>"#,
    ),
    (
        "size",
        r#"<path d="M20 12H12V20M44 12H52V20M20 52H12V44M44 52H52V44"/><path d="M24 24H40V40H24Z"/>"#,
    ),
    (
        "shape",
        r#"<path d="M12 40C12 16 52 16 52 40C52 54 12 54 12 40Z"/><path fill="FFF" stroke="none" d="M32 16a6 6 0 1 0 .1 0ZM12 34a6 6 0 1 0 .1 0ZM52 34a6 6 0 1 0 .1 0Z"/>"#,
    ),
    (
        "star",
        r#"<path d="M32 9L39 25L56 27L43 39L47 56L32 47L17 56L21 39L8 27L25 25Z"/>"#,
    ),
    // Settings of the tools.
    (
        "magnet",
        r#"<path d="M15 10V34A17 17 0 0 0 49 34V10H38V34A6 6 0 0 1 26 34V10Z"/><path d="M15 21H26M38 21H49"/>"#,
    ),
    (
        "axes_part",
        r#"<path d="M22 44L22 12M22 44L52 50M22 44L10 56"/><path fill="FFF" stroke="none" d="M22 5L28 16H16Z"/>"#,
    ),
    (
        "axes_craft",
        r#"<path d="M32 8A24 24 0 1 0 32.1 8M8 32H56M32 8C18 20 18 44 32 56C46 44 46 20 32 8"/>"#,
    ),
    (
        "mirror",
        r#"<path stroke-dasharray="6 5" d="M32 6V58"/><path d="M24 16V48L8 40V24Z"/><path fill="FFF" d="M40 16V48L56 40V24Z"/>"#,
    ),
    (
        "radial",
        r#"<path d="M32 23A9 9 0 1 0 32.1 23"/><path fill="FFF" stroke="none" d="M27 5H37V16H27ZM27 48H37V59H27ZM5 27H16V37H5ZM48 27H59V37H48Z"/>"#,
    ),
    (
        "nodes",
        r#"<path d="M32 20V6M32 58V44"/><path d="M32 20A12 12 0 1 0 32.1 20"/>"#,
    ),
    (
        "skin",
        r#"<path d="M8 48C20 26 44 26 56 48"/><path fill="FFF" stroke="none" d="M26 8H38V30H26Z"/>"#,
    ),
    (
        "markers",
        r#"<path d="M32 10A22 22 0 1 0 32.1 10"/><path fill="FFF" stroke="none" d="M32 10A22 22 0 0 1 54 32H32ZM32 54A22 22 0 0 1 10 32H32Z"/>"#,
    ),
    (
        "cutaway",
        r#"<path d="M14 14H50V50H14Z"/><path d="M14 50L50 14M26 50L50 26M38 50L50 38"/>"#,
    ),
    (
        "frame",
        r#"<path d="M8 20V8H20M44 8H56V20M56 44V56H44M20 56H8V44"/><path fill="FFF" stroke="none" d="M32 25a7 7 0 1 0 .1 0Z"/>"#,
    ),
    (
        "undo",
        r#"<path d="M16 24H40A13 13 0 0 1 40 50H22"/><path fill="FFF" stroke="none" d="M22 10V38L6 24Z"/>"#,
    ),
    (
        "redo",
        r#"<path d="M48 24H24A13 13 0 0 0 24 50H42"/><path fill="FFF" stroke="none" d="M42 10V38L58 24Z"/>"#,
    ),
    (
        "save",
        r#"<path d="M10 10H44L54 20V54H10Z"/><path d="M20 10V24H40V10M20 54V36H44V54"/>"#,
    ),
    (
        "open",
        r#"<path d="M8 50V14H26L32 22H54V30M8 50L18 30H60L50 50Z"/>"#,
    ),
    (
        "new",
        r#"<path d="M14 8H38L50 20V56H14Z"/><path d="M32 26V46M22 36H42"/>"#,
    ),
    (
        "copy",
        r#"<path d="M22 22H54V54H22Z"/><path d="M42 22V10H10V42H22"/>"#,
    ),
    (
        "bin",
        r#"<path d="M10 18H54M24 18V9H40V18M16 18L20 56H44L48 18M27 28V46M37 28V46"/>"#,
    ),
    (
        "pick_up",
        r#"<path d="M32 38V10M12 34V54H52V34"/><path fill="FFF" stroke="none" d="M32 4L43 20H21Z"/>"#,
    ),
    (
        "tree",
        r#"<path d="M14 8V50H30M14 28H30"/><path d="M32 20H54V36H32ZM32 42H54V58H32Z"/>"#,
    ),
    (
        "grid",
        r#"<path d="M9 9H27V27H9ZM37 9H55V27H37ZM9 37H27V55H9ZM37 37H55V55H37Z"/>"#,
    ),
    (
        "launch",
        r#"<path fill="FFF" stroke="none" d="M32 4C45 14 46 30 42 44H22C18 30 19 14 32 4ZM19 34L10 48V56L22 48ZM45 34L54 48V56L42 48ZM27 48H37L32 62Z"/>"#,
    ),
    (
        "tune",
        r#"<path d="M8 18H56M8 32H56M8 46H56"/><path fill="FFF" stroke="none" d="M20 10h8v16h-8zM38 24h8v16h-8zM16 38h8v16h-8z"/>"#,
    ),
    // Categories, in the catalogue's order.
    (
        "cat_0",
        r#"<path d="M20 12H44L54 50H10Z"/><path fill="FFF" stroke="none" d="M25 20H39L42 32H22Z"/>"#,
    ),
    (
        "cat_1",
        r#"<path d="M16 8H48V56H16ZM16 24H48M16 40H48M16 8L48 24M48 24L16 40M16 40L48 56"/>"#,
    ),
    (
        "cat_2",
        r#"<path d="M18 16C18 6 46 6 46 16V48C46 58 18 58 18 48ZM18 34H46"/>"#,
    ),
    (
        "cat_3",
        r#"<path d="M24 8H40V20L52 44H12L24 20Z"/><path d="M22 52L20 60M32 52V62M42 52L44 60"/>"#,
    ),
    (
        "cat_4",
        r#"<path fill="FFF" stroke="none" d="M37 4L12 36H29L24 60L52 26H34Z"/>"#,
    ),
    (
        "cat_5",
        r#"<path d="M32 8A10 10 0 1 0 32.1 8M12 56C12 36 52 36 52 56Z"/>"#,
    ),
    (
        "cat_6",
        r#"<path d="M10 22C10 44 30 54 42 54ZM26 38L42 22M32 58H14L22 46"/><path d="M40 8C50 10 55 15 56 24"/>"#,
    ),
    (
        "cat_7",
        r#"<path fill="FFF" stroke="none" d="M32 4C36 8 36 14 36 24L60 40V46L36 38V50L44 56V60L32 57L20 60V56L28 50V38L4 46V40L28 24C28 14 28 8 32 4Z"/>"#,
    ),
    (
        "cat_8",
        r#"<path d="M32 8A24 24 0 1 0 32.1 8M32 22A10 10 0 1 0 32.1 22"/>"#,
    ),
    (
        "cat_9",
        r#"<path d="M8 36H56L48 52H16ZM30 36V8L48 28H30"/>"#,
    ),
    (
        "cat_10",
        r#"<path d="M32 6C54 6 56 26 38 44H26C8 26 10 6 32 6ZM26 50H38V58H26Z"/>"#,
    ),
    (
        "cat_11",
        r#"<path d="M52 16A14 14 0 0 1 33 33L17 53A6 6 0 0 1 9 45L29 30A14 14 0 0 1 46 11L38 19L43 24Z"/>"#,
    ),
    // Workspaces.
    (
        "build",
        r#"<path d="M32 6L54 18V44L32 58L10 44V18ZM10 18L32 31L54 18M32 31V58"/>"#,
    ),
    (
        "paint",
        r#"<path d="M10 10H46V26H10ZM46 18H56V36H32V44"/><path fill="FFF" stroke="none" d="M26 43H38V60H26Z"/>"#,
    ),
    (
        "analyse",
        r#"<path d="M8 8V56H56"/><path d="M16 44L28 30L38 38L54 14"/>"#,
    ),
    (
        "keys",
        r#"<path d="M6 16H58V48H6ZM16 26H18M27 26H29M38 26H40M48 26H50M18 38H46"/>"#,
    ),
    ("minus", r#"<path stroke-width="7" d="M14 32H50"/>"#),
    ("plus", r#"<path stroke-width="7" d="M14 32H50M32 14V50"/>"#),
    (
        "warn",
        r#"<path d="M32 8L58 54H6Z"/><path stroke-width="6" d="M32 26V38M32 45V46.5"/>"#,
    ),
];

/// The name the UI knows glyph `name` by.
pub fn glyph(name: &str) -> String {
    format!("ui_vc_{name}")
}

/// Put them in the icon library.
pub fn install(lib: &mut engine_ui::icons::IconLibrary) {
    for (name, body) in GLYPHS {
        let svg = format!(
            "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 64 64\"><g fill=\"none\" \
             stroke=\"#ffffff\" stroke-width=\"4.6\" stroke-linejoin=\"round\" \
             stroke-linecap=\"round\">{}</g></svg>",
            body.replace("FFF", "#ffffff")
        );
        if let Err(e) = lib.add(&glyph(name), &svg) {
            tracing::warn!("{e}");
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn every_glyph_parses() {
        let mut lib = engine_ui::icons::IconLibrary::default();
        super::install(&mut lib);
        for (name, _) in super::GLYPHS {
            assert!(lib.contains(&super::glyph(name)), "{name}");
        }
    }
}
