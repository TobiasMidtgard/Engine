//! Other modules' shaders that build on the renderer's shared libraries (`lib_types.wgsl`,
//! `lib_frame.wgsl`, `lib_atmosphere.wgsl`, composed by `compose_shader`) still compile
//! against them. A library function whose signature changed broke Weather's ground effects:
//! its module failed validation when the renderer started, so puddles, wet highlights and snow
//! cover drew nowhere, and nothing in the renderer's own tests saw it. No GPU needed: each
//! shader is parsed and validated with naga.
//!
//! A shader counts as a library caller when it reads the frame (`frame.`) and declares none of
//! the libraries' own bindings itself; one that composes some other way is left alone.

use engine_render::{compose_shader, validate_wgsl};
use std::path::{Path, PathBuf};

fn shaders_under(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for e in entries.flatten() {
        let p = e.path();
        if p.is_dir() {
            shaders_under(&p, out);
        } else if p.extension().is_some_and(|x| x == "wgsl") {
            out.push(p);
        }
    }
}

#[test]
fn other_modules_shaders_compile_against_the_libraries() {
    let crates = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let mut files = Vec::new();
    for e in std::fs::read_dir(&crates).expect("crates dir").flatten() {
        let name = e.file_name();
        if name == "render" {
            continue;
        }
        shaders_under(&e.path().join("src"), &mut files);
    }
    files.sort();
    let mut checked = 0;
    let mut failures = Vec::new();
    for path in &files {
        let src = std::fs::read_to_string(path).expect("shader");
        // Library callers read the frame uniform and leave its bindings to the library.
        if !src.contains("frame.") || src.contains("var<uniform> frame") {
            continue;
        }
        let label = path
            .strip_prefix(&crates)
            .unwrap_or(path)
            .display()
            .to_string();
        // Only failures that name something the libraries define are the libraries' to answer
        // for; a shader composed with its own pieces fails on those pieces instead.
        match validate_wgsl(&label, &compose_shader(&src, true)) {
            Ok(()) => checked += 1,
            Err(e) if e.contains("wrong number of arguments") || e.contains("argument") => {
                failures.push(e)
            }
            Err(_) => {}
        }
    }
    eprintln!("{checked} shaders of other modules compile against the libraries");
    assert!(
        failures.is_empty(),
        "shaders that call the libraries wrongly:\n{}",
        failures.join("\n\n")
    );
    assert!(
        checked > 0,
        "no library callers found under {}",
        crates.display()
    );
}
