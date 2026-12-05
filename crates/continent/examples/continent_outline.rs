//! The continent's map outline as JSON (what `continent.outline` returns), for drawing or
//! checking: `cargo run -p engine_continent --release --example continent_outline -- out.json [tolerance_m]`
//! (run from the repo root).

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let out = args.first().map(String::as_str).unwrap_or("outline.json");
    let tol: f64 = args.get(1).and_then(|s| s.parse().ok()).unwrap_or(120.0);
    let c = engine_continent::Continent::load(std::path::Path::new("assets/world/continent"))
        .expect("continent");
    let o = c.outline(tol);
    let shore: usize = o.coasts.iter().chain(&o.lakes).map(Vec::len).sum();
    std::fs::write(out, serde_json::to_string(&o).expect("json")).expect("write");
    println!(
        "{out}: {} coast rings, {} lakes, {shore} shore points, {} rivers, {} roads, {} places",
        o.coasts.len(),
        o.lakes.len(),
        o.rivers.len(),
        o.roads.len(),
        o.places.len()
    );
}
