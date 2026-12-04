//! Records load from `records/**` in path order, then the plugins in their load order, at
//! startup and on `records.reload`.

use std::path::PathBuf;

use engine_core::prelude::*;
use engine_core::registry::call_api;
use engine_world::*;
use serde_json::json;

fn folder(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("records-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("records/items")).unwrap();
    std::fs::create_dir_all(dir.join("plugins")).unwrap();
    let write = |p: &str, v: serde_json::Value| {
        std::fs::write(dir.join(p), serde_json::to_string_pretty(&v).unwrap()).unwrap()
    };
    write(
        "records/items/weapons.json",
        json!({"kind": "item", "records": [{"id": "iron_sword", "value": 40, "weight": 3.5}]}),
    );
    write(
        "records/people.json",
        json!([{"kind": "npc", "id": "ilse", "name": "Ilse Moorcroft", "home": "valley.inn"}]),
    );
    write(
        "plugins/b.json",
        json!([{"kind": "item", "id": "iron_sword", "value": 60}]),
    );
    write(
        "plugins/a.json",
        json!([{"kind": "item", "id": "iron_sword", "value": 50, "weight": 3.0}]),
    );
    // b after a: b's value wins.
    std::fs::write(
        dir.join("plugins/load_order.txt"),
        "# mods\na.json\nb.json\nmissing.json\n",
    )
    .unwrap();
    dir
}

#[test]
fn startup_loads_the_records_then_the_plugins_in_order() {
    let dir = folder("startup");
    let mut app = App::new();
    app.world.insert_resource(RecordsConfig {
        load_at_startup: true,
        root: Some(dir.to_string_lossy().into_owned()),
    });
    app.add_plugins(WorldPlugin);
    app.update();
    let records = app.world.resource::<Records>();
    assert_eq!(records.len(), 2);
    let sword = records.by_ref("item.iron_sword").unwrap();
    assert_eq!(sword.data["value"], 60);
    assert_eq!(sword.data["weight"], 3.0);
    assert_eq!(
        sword.sources,
        [
            "records/items/weapons.json",
            "plugins/a.json",
            "plugins/b.json"
        ]
    );
    assert_eq!(records.errors.len(), 1, "{:?}", records.errors);
    assert_eq!(records.conflicts().len(), 1);
    assert_eq!(records.conflicts()[0].winner, "plugins/b.json");

    let got = call_api(&mut app.world, "records.get", json!({"ref": "npc.ilse"})).unwrap();
    assert_eq!(got["data"]["name"], "Ilse Moorcroft");
    let listed = call_api(&mut app.world, "records.list", json!({})).unwrap();
    assert_eq!(listed["records"], json!({"item": 1, "npc": 1}));

    // A plugin changes on disk: reload picks it up.
    std::fs::write(
        dir.join("plugins/b.json"),
        r#"[{"kind": "item", "id": "iron_sword", "value": 75}]"#,
    )
    .unwrap();
    call_api(&mut app.world, "records.reload", json!({})).unwrap();
    let records = app.world.resource::<Records>();
    assert_eq!(records.by_ref("item.iron_sword").unwrap().data["value"], 75);
    let _ = std::fs::remove_dir_all(&dir);
}
