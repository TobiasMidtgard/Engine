#!/usr/bin/env python3
"""Sickness, venom, corruption and the afflictions of the blood, from the player wiki.

Reads wiki/src/play/status-effects.md and wiki/src/magic/corruption.md:

* **Lasting conditions** (Condition | How you get it | What it does): the diseases the rules know
  and how each is caught; **Poisoned** in "From wounds and poison" for venom.
* **The five stages** (the `tiers` block): what each stage of corruption shows and how the world
  treats you at it.
* **Afflictions**: vampirism's and lycanthropy's gifts, needs and law.

The wiki says what each condition is; AFFLICTIONS below gives the numbers the rules read (who
passes it on and how often, how long it waits before it shows, what it does to the body, what
cures it, what it does to the face). STAGES gives corruption's thresholds, powers and looks. The
numbers and the symptoms are STAND-IN until Tobias sets them.

Powers ending in "_scale" multiply (1 is no change); the rest add, as titles' and the roads'
do. engine_rpg::afflictions says what each key does and who reads it. A look is a set of changes
to the face (skin_redness, eye_redness, pupil, limbal, lipochrome, sweat), added to the face the
character was made with and taken off again when the condition goes.

Writes assets/records/rpg/afflictions.json (kind affliction) and
assets/records/rpg/corruption.json (kind corruption_stage) in the engine's records format.
"""

import json
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[3]
STATUS = ROOT / "wiki" / "src" / "play" / "status-effects.md"
CORRUPTION = ROOT / "wiki" / "src" / "magic" / "corruption.md"
OUT_AFFLICTIONS = ROOT / "assets" / "records" / "rpg" / "afflictions.json"
OUT_STAGES = ROOT / "assets" / "records" / "rpg" / "corruption.json"

FEVER_CURES = ["clean_blood_tonic", "brew_cleanse"]

# id: the wiki row it comes from (its name in the wiki), then the rules' numbers.
AFFLICTIONS = {
    "rot_lung": {
        "wiki": "Rot lung",
        "kind": "disease",
        "caught_from": ["house_rat"],
        "chance": 0.06,
        "incubation_h": 8,
        "powers": {"stamina_scale": 0.75},
        "cures": FEVER_CURES,
        "healer_chits": 30,
        "symptoms": "A wet cough that won't shift; a flight of stairs leaves you blowing.",
        "look": {"skin_redness": -0.12, "eye_redness": 0.25, "sweat": 0.3},
        "colour": [0.62, 0.7, 0.4],
    },
    "grey_fever": {
        "wiki": "Grey fever",
        "kind": "disease",
        "places": ["rillvault"],
        "incubation_h": 12,
        "powers": {"endurance": -2},
        "cures": ["grey_fever_cure"],
        "symptoms": "Grey at the lips, cold at the fingers; you tire at nothing.",
        "look": {"skin_redness": -0.25, "eye_redness": 0.2, "sweat": 0.5},
        "colour": [0.6, 0.64, 0.68],
    },
    "quarry_shakes": {
        "wiki": "Quarry shakes",
        "kind": "disease",
        "places": ["hushstone"],
        "incubation_h": 24,
        "powers": {"mana_regen_scale": 0.5},
        "cures": ["brew_cleanse"],
        "healer_chits": 40,
        "symptoms": "A tremor in the hands that gets worse when you reach for the Fundaments.",
        "look": {"sweat": 0.2},
        "colour": [0.7, 0.66, 0.9],
    },
    "spill_touched": {
        "wiki": "Spill-touched",
        "kind": "disease",
        "places": ["spill"],
        "powers": {"spill_touched": 1},
        "symptoms": "Small things about your body are not quite as they were this morning.",
        "look": {"lipochrome": 0.4},
        "colour": [0.4, 1.0, 0.85],
    },
    "venom": {
        "wiki": "Poisoned",
        "kind": "poison",
        "caught_from": ["lantern_spider"],
        "chance": 0.5,
        "lasts_s": 25,
        "dps": 2.5,
        "cures": FEVER_CURES,
        "healer_chits": 10,
        "symptoms": "Your blood runs hot and slow, and the wound throbs.",
        "look": {"skin_redness": -0.1, "sweat": 0.4},
        "colour": [0.5, 0.85, 0.25],
    },
    "sanguine_fever": {
        "wiki": "Vampirism",
        "name": "Sanguine fever",
        "kind": "disease",
        "caught_from": ["vampire"],
        "chance": 0.12,
        "incubation_h": 0,
        "lasts_days": 3,
        "becomes": "vampirism",
        "got": "A vampire's bite",
        "does": "Nothing you can see yet; in three days, vampirism.",
        "cures": FEVER_CURES,
        "healer_chits": 60,
        "symptoms": "The daylight aches behind your eyes, and food tastes of nothing.",
        "look": {"skin_redness": -0.15, "pupil": 0.15},
        "colour": [0.75, 0.12, 0.18],
    },
    "vampirism": {
        "wiki": "Vampirism",
        "kind": "affliction",
        "powers": {"fire_harm_scale": 1.25, "cold_harm_scale": 0.75, "blood_spells_scale": 0.8},
        "night_powers": {"hit_scale": 1.15, "regen_scale": 2.0},
        "sun_harm": 0.012,
        "holds_corruption": 2,
        "stages": [
            {"name": "Sated", "text": "Warm-skinned and calm; you could pass for anyone.",
             "powers": {}, "look": {}},
            {"name": "Thirsty", "text": "One night without blood. The sun stings.",
             "powers": {"hit_scale": 1.05}, "look": {"skin_redness": -0.1}},
            {"name": "Starving", "text": "Two nights. Pale and cold; people look twice.",
             "powers": {"hit_scale": 1.1, "drain": 0.1}, "look": {"skin_redness": -0.2,
                                                                  "eye_redness": 0.2}},
            {"name": "Ravenous", "text": "Three nights and more. The sun is fire; so is the "
             "thirst, and the people near you can tell.", "powers": {"hit_scale": 1.15,
                                                                     "drain": 0.15},
             "look": {"skin_redness": -0.3, "eye_redness": 0.4, "pupil": 0.3}},
        ],
        "symptoms": "Sunlight burns you; thirst grows every night you don't feed.",
        "look": {"skin_redness": -0.2, "pupil": 0.2},
        "colour": [0.85, 0.08, 0.14],
    },
    "wolf_fever": {
        "wiki": "Lycanthropy",
        "name": "Wolf fever",
        "kind": "disease",
        "caught_from": ["werebeast"],
        "chance": 0.12,
        "lasts_days": 2,
        "becomes": "lycanthropy",
        "got": "A werebeast's bite",
        "does": "Nothing you can see yet; in two days, lycanthropy.",
        "cures": FEVER_CURES,
        "healer_chits": 60,
        "symptoms": "You smell the larder from the yard, and the moon keeps you awake.",
        "look": {"lipochrome": 0.35},
        "colour": [0.95, 0.7, 0.25],
    },
    "lycanthropy": {
        "wiki": "Lycanthropy",
        "kind": "affliction",
        "powers": {"keen_senses": 1},
        "form_powers": {
            "hit_scale": 1.8,
            "health_scale": 1.5,
            "poise_scale": 1.6,
            "fight_regen": 0.02,
            "no_casting": 1,
            "no_tools": 1,
        },
        "form_h": 3.0,
        "moon_forces": True,
        "symptoms": "The full moon forces the change, wherever you are; silver and wolfsbane hurt.",
        "look": {"lipochrome": 0.25},
        "form_look": {"lipochrome": 1.0, "pupil": -0.3, "eye_redness": 0.3},
        "colour": [0.95, 0.55, 0.15],
    },
}

# Corruption's stages: the threshold (of magic's 0..100), the powers and the face.
STAGES = {
    "Touched": (5, {"animals_uneasy": 1}, {}),
    "Marked": (20, {"animals_uneasy": 1, "temples_refuse": 1, "searched": 1},
               {"pupil": 0.35, "limbal": 0.3}),
    "Tainted": (40, {"animals_uneasy": 1, "temples_refuse": 1, "searched": 1,
                     "healed_scale": 0.5, "regen_scale": 0.75},
                {"pupil": 0.4, "limbal": 0.35, "skin_redness": -0.15}),
    "Hollowed": (65, {"animals_uneasy": 1, "temples_refuse": 1, "searched": 1,
                      "healed_scale": 0.5, "regen_scale": 0.75, "people_flee": 1,
                      "clean_healers_refuse": 1},
                 {"pupil": 0.5, "limbal": 0.4, "skin_redness": -0.25, "eye_redness": 0.35}),
    "Claimed": (90, {"animals_uneasy": 1, "temples_refuse": 1, "searched": 1,
                     "healed_scale": 0.5, "regen_scale": 0.75, "people_flee": 1,
                     "clean_healers_refuse": 1, "wound_notices": 1},
                {"pupil": 0.6, "limbal": 0.5, "skin_redness": -0.35, "eye_redness": 0.5}),
}


def slug(name):
    s = name.lower().replace("'", "").replace("’", "")
    s = re.sub(r"[^a-z0-9]+", "_", s).strip("_")
    return s


def strip_md(text):
    text = re.sub(r"\[([^\]]+)\]\([^)]*\)", r"\1", text)
    text = re.sub(r"\s*\(see [^)]*\)", "", text)
    text = re.sub(r";\s*see\s.*$", "", text)
    return text.replace("**", "").strip()


def table(lines, head):
    """The rows of every table whose header row starts with `head`."""
    out, inside = [], False
    for line in lines:
        if line.startswith(head):
            inside = True
            continue
        if not inside:
            continue
        if line.startswith("|---"):
            continue
        if not line.startswith("|"):
            inside = False
            continue
        out.append([strip_md(c) for c in line.strip().strip("|").split("|")])
    return out


def capital(text):
    return text[:1].upper() + text[1:]


def bullets(lines, heading):
    """`- **Name**: text` bullets under a `### heading`, as {name: text}."""
    out, inside = {}, False
    for line in lines:
        if line.startswith("### "):
            inside = line[4:].strip() == heading
            continue
        if inside and line.startswith("## "):
            break
        m = re.match(r"- \*\*([^*]+)\*\*:\s*(.*)", line)
        if inside and m:
            out[m.group(1).strip()] = strip_md(m.group(2))
        elif inside and out and line.startswith("  ") and line.strip():
            last = list(out)[-1]
            out[last] += " " + strip_md(line.strip())
    return out


def tiers(lines):
    """Corruption's `tiers` block: (name, shows, world, stage)."""
    out, inside = [], False
    for line in lines:
        if line.startswith("```tiers"):
            inside = True
            continue
        if inside and line.startswith("```"):
            break
        if inside and "|" in line and not line.startswith("title:"):
            name, text, stage = [c.strip() for c in line.split("|")]
            shows = re.search(r"\*\*Shows:\*\*\s*(.*?)\s*\*\*The world:\*\*", text)
            world = re.search(r"\*\*The world:\*\*\s*(.*)$", text)
            out.append((name, strip_md(shows.group(1)) if shows else "",
                        strip_md(world.group(1)) if world else "", stage))
    return out


def main():
    status = STATUS.read_text().splitlines()
    corruption = CORRUPTION.read_text().splitlines()
    rows = {}
    for cells in table(status, "| Condition"):
        rows[cells[0]] = {"got": cells[1], "does": cells[2]}
    for cells in table(status, "| Effect | Builds from | What it does | Lasts | Ends with"):
        rows.setdefault(cells[0], {"got": cells[1], "does": cells[2], "ends": cells[4]})
    blood = {
        "Vampirism": bullets(corruption, "Vampirism"),
        "Lycanthropy": bullets(corruption, "Lycanthropy"),
    }
    records, unknown = [], []
    for aid, rule in AFFLICTIONS.items():
        wiki = rule["wiki"]
        row = rows.get(wiki)
        if wiki in blood:
            b = blood[wiki]
            row = {"got": "a bite, or a ritual",
                   "does": b.get("Gifts", ""), "needs": b.get("Needs", ""),
                   "law": b.get("The law", "")}
        if row is None:
            unknown.append(wiki)
            continue
        rec = {
            "id": aid,
            "name": rule.get("name", wiki),
            "class": rule["kind"],
            "got": capital(rule.get("got", row.get("got", ""))),
            "does": capital(rule.get("does", row.get("does", ""))),
            "needs": "" if rule.get("becomes") else capital(row.get("needs", "")),
            "law": "" if rule.get("becomes") else capital(row.get("law", "")),
            "symptoms": rule["symptoms"],
            "caught_from": rule.get("caught_from", []),
            "places": rule.get("places", []),
            "chance": rule.get("chance", 0.0),
            "incubation_h": rule.get("incubation_h", 0),
            "lasts_days": rule.get("lasts_days", 0),
            "lasts_s": rule.get("lasts_s", 0),
            "dps": rule.get("dps", 0.0),
            "becomes": rule.get("becomes", ""),
            "powers": rule.get("powers", {}),
            "night_powers": rule.get("night_powers", {}),
            "form_powers": rule.get("form_powers", {}),
            "form_h": rule.get("form_h", 0.0),
            "moon_forces": rule.get("moon_forces", False),
            "sun_harm": rule.get("sun_harm", 0.0),
            "holds_corruption": rule.get("holds_corruption", 0),
            "stages": rule.get("stages", []),
            "cures": rule.get("cures", []),
            "healer_chits": rule.get("healer_chits", 0),
            "look": rule.get("look", {}),
            "form_look": rule.get("form_look", {}),
            "colour": rule["colour"],
        }
        records.append(rec)
    stages = []
    for name, shows, world, stage in tiers(corruption):
        rule = STAGES.get(name)
        if rule is None:
            unknown.append(name)
            continue
        at, powers, look = rule
        stages.append({
            "id": slug(name),
            "name": name,
            "stage": int(re.sub(r"\D", "", stage) or 0),
            "at": at,
            "shows": shows,
            "world": world,
            "powers": powers,
            "look": look,
        })
    OUT_AFFLICTIONS.write_text(json.dumps({
        "kind": "affliction",
        "about": "Diseases, venom and the afflictions of the blood, from the player wiki's "
        "play/status-effects.md and magic/corruption.md (generated by "
        "crates/rpg/data/afflictions_from_wiki.py: do not edit by hand). The wiki gives what "
        "each is and how it is caught; the script gives the numbers, the cures, the symptoms "
        "and the looks (STAND-IN).",
        "records": records,
    }, indent=1, ensure_ascii=False) + "\n")
    OUT_STAGES.write_text(json.dumps({
        "kind": "corruption_stage",
        "about": "The five stages of corruption, from the player wiki's magic/corruption.md "
        "(generated by crates/rpg/data/afflictions_from_wiki.py: do not edit by hand). The "
        "wiki gives what each shows and how the world treats it; the script gives the "
        "threshold, the powers and the face (STAND-IN).",
        "records": stages,
    }, indent=1, ensure_ascii=False) + "\n")
    print(f"{len(records)} afflictions -> {OUT_AFFLICTIONS.relative_to(ROOT)}")
    print(f"{len(stages)} stages -> {OUT_STAGES.relative_to(ROOT)}")
    if unknown:
        print("no wiki row for:", ", ".join(unknown), file=sys.stderr)
        return 1
    if len(stages) != 5:
        print(f"expected 5 corruption stages, found {len(stages)}", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
