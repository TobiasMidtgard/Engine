#!/usr/bin/env python3
"""Enchantments and the vessels that hold them, from the player wiki.

Reads wiki/src/magic/enchanting.md:

* **Vessels** (Vessel | Capacity | Holds best): how much magic each material holds, and what it
  holds best or only.
* **Enchantments worth knowing** (Enchantment | Rank | What it does) under Weapons, Armour and
  shields, Clothing and jewellery, and Tools: each enchantment, its rank and what it does.
* **Dark enchanting**: hungry and cursed work.

The wiki says what each enchantment is; ENCHANTMENTS below gives the numbers the rules read
(what it does to a struck body or its wearer at full strength, which spell's effect knowing it
needs, what a scroll or wand of it fires) and its colour. The numbers are STAND-IN until Tobias
sets them. Powers ending in "_scale" multiply (1 is no change); the rest add. engine_rpg's
enchanting module says what each key does and who reads it; keys it does not act on are story
keys for Movement, Combat and Scripting to read.

Writes assets/records/rpg/enchantments.json (kind enchantment) and
assets/records/rpg/vessels.json (kind vessel) in the engine's records format.
"""

import json
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[3]
PAGE = ROOT / "wiki" / "src" / "magic" / "enchanting.md"
OUT_ENCHANTMENTS = ROOT / "assets" / "records" / "rpg" / "enchantments.json"
OUT_VESSELS = ROOT / "assets" / "records" / "rpg" / "vessels.json"

# How much of a vessel each rank fills.
SIZE = {"Novice": 1, "Apprentice": 2, "Adept": 3, "Expert": 5, "Master": 7}

# The wiki's sections, and the kinds of item each one's enchantments go into.
SECTIONS = {
    "Weapons": ["weapon"],
    "Armour and shields": ["armour", "shield"],
    "Clothing and jewellery": ["clothing", "jewellery"],
    "Tools": ["tool"],
}

FIRE = [1.0, 0.45, 0.12]
FROST = [0.55, 0.8, 1.0]
STORM = [0.62, 0.7, 1.0]
CLEAN = [1.0, 0.92, 0.62]
LIFE = [0.45, 0.9, 0.45]
MIND = [0.75, 0.55, 1.0]
DARK = [0.55, 0.05, 0.12]
PLAIN = [0.8, 0.82, 0.9]

# id: when it fires ("hit", "struck", "worn"), its kind (for a vessel's best and only), the
# spell effect (Magic's effect key) whose knowing lets you bind it, its powers at full strength,
# what a scroll or a wand of it fires ("bolt"), and its colour. "story" marks enchantments whose
# keys only other modules or the story read.
ENCHANTMENTS = {
    # Weapons: on hit.
    "ember_edge": dict(on="hit", element="fire", needs="fire", colour=FIRE,
                       powers={"fire_hit": 3, "burn_dps": 3, "burn_s": 4},
                       bolt={"fire": 22, "burn_s": 4}),
    "frostbite": dict(on="hit", element="frost", needs="frost", colour=FROST,
                      powers={"cold_hit": 5, "chill": 1, "freeze_at": 5, "freeze_s": 3},
                      bolt={"cold": 20, "chill": 2}),
    "arc": dict(on="hit", element="storm", needs="storm", colour=STORM,
                powers={"storm_hit": 6, "jump_m": 6, "jump_scale": 0.5},
                bolt={"storm": 24, "jump_m": 6, "jump_scale": 0.5}),
    "subduer": dict(on="hit", element="mind", needs="calm", colour=MIND, story=True,
                    powers={"knock_out": 1}),
    "glint": dict(on="hit", element="none", needs="blade", colour=[0.78, 0.62, 1.0],
                  powers={"every_nth": 3, "glint_hit": 10, "glint_m": 8}),
    "homing_fletch": dict(on="hit", element="none", needs="pull", colour=PLAIN, story=True,
                          powers={"homing": 1}),
    "returning": dict(on="hit", element="none", needs="recall", colour=PLAIN, story=True,
                      powers={"returning": 1}),
    "sunder": dict(on="hit", element="storm", needs="blade", colour=[0.92, 0.5, 1.0],
                   powers={"armour_pierce": 0.35}),
    "rend": dict(on="hit", element="none", needs="blade", colour=[0.85, 0.22, 0.2],
                 powers={"rend_hit": 6, "rend_max": 3}),
    "radiant": dict(on="hit", element="clean", needs="light", colour=CLEAN,
                    powers={"undead_hit": 12, "heal_on_hit": 2},
                    bolt={"light": 20, "undead_scale": 2}),
    # Armour and shields: worn, or when struck.
    "emberward": dict(on="worn", element="fire", needs="ward", colour=FIRE,
                      powers={"resist_fire": 0.4}),
    "stormward": dict(on="worn", element="storm", needs="ward", colour=STORM,
                      powers={"resist_storm": 0.4, "magic_harm_scale": 0.85}),
    "wardens_skin": dict(on="struck", element="none", needs="ward", colour=PLAIN, story=True,
                         powers={"block_soak": 1}),
    "bramble_mail": dict(on="struck", element="life", needs="wilds", colour=LIFE,
                         powers={"thorns": 5}),
    "rebound": dict(on="struck", element="none", needs="push", colour=PLAIN, story=True,
                    powers={"rebound": 1}),
    "stillness": dict(on="worn", element="mind", needs="veil", colour=MIND,
                      powers={"silent_armour": 1}),
    "second_wind": dict(on="worn", element="life", needs="heal", colour=LIFE,
                        powers={"second_wind": 1}),
    "hushlined": dict(on="worn", element="none", needs="ward", colour=[0.5, 0.52, 0.6],
                      powers={"magic_harm_scale": 0.7, "spell_power": -0.15}),
    # Clothing and jewellery: worn.
    "glow": dict(on="worn", element="clean", needs="light", colour=CLEAN,
                 powers={"light": 1}),
    "warm_hands": dict(on="worn", element="fire", needs="fire", colour=FIRE,
                       powers={"resist_frost": 0.25, "warmth": 2}),
    "featherfall": dict(on="worn", element="none", needs="lift", colour=PLAIN,
                        powers={"safe_fall_m": 6, "fall_harm_scale": 0.5}),
    "night_eyes": dict(on="worn", element="clean", needs="light", colour=CLEAN, story=True,
                       powers={"night_eyes": 1}),
    "clarity": dict(on="worn", element="mind", needs="heal", colour=MIND,
                    powers={"mana_regen_scale": 1.5}),
    "lightfoot": dict(on="worn", element="none", needs="haste", colour=PLAIN,
                      powers={"speed_scale": 1.1, "sneak": 0.1}),
    "water_walking": dict(on="worn", element="none", needs="lift", colour=FROST, story=True,
                          powers={"water_walking": 1}),
    "truthsense": dict(on="worn", element="mind", needs="phantasm", colour=MIND, story=True,
                       powers={"truthsense": 1}),
    "all_tongues": dict(on="worn", element="mind", needs="command", colour=MIND, story=True,
                        powers={"all_tongues": 1}),
    # Tools: while carried.
    "silent_pick": dict(on="worn", element="mind", needs="veil", colour=MIND,
                        powers={"silent_pick": 1}),
    "patient_rope": dict(on="worn", element="none", needs="grip", colour=PLAIN, story=True,
                         powers={"patient_rope": 1}),
    "dry_pocket": dict(on="worn", element="none", needs="ward", colour=FROST, story=True,
                       powers={"dry_pocket": 1}),
    "lightened_pack": dict(on="worn", element="none", needs="lift", colour=PLAIN,
                           powers={"carry_scale": 1.5}),
    "seekers_compass": dict(on="worn", element="none", needs="recall", colour=PLAIN,
                            story=True, powers={"seekers_compass": 1}),
    "lockward": dict(on="worn", element="storm", needs="grip", colour=STORM, story=True,
                     powers={"lockward": 1}),
}

# Dark enchanting (the wiki's bullets): not in the tables, so named here (STAND-IN names).
DARK_WORK = {
    "hunger": dict(wiki="Hungry items", name="Hunger", rank="Adept", items=["weapon"],
                   on="hit", element="dark", needs="drain", colour=DARK,
                   powers={"drain": 0.3, "starve_days": 3, "starve_dps": 2}),
    "binding_curse": dict(wiki="Cursed items", name="Binding curse", rank="Adept",
                          items=["clothing", "jewellery"], on="worn", element="dark",
                          needs="chains", colour=DARK,
                          powers={"cursed": 1, "spell_power": 0.1}),
}

# The wiki's vessel names → ids, and the vessels it leaves out (STAND-IN): what cloth, leather,
# a blank scroll's paper and a wand hold.
VESSEL_IDS = {"Patternwork tile": "patternwork_tiles"}
MORE_VESSELS = [
    {"id": "cloth", "name": "Cloth", "capacity": 1, "only": [], "best": [],
     "holds": "Anything small (stand-in)", "drinks": False},
    {"id": "leather", "name": "Leather", "capacity": 1, "only": [], "best": [],
     "holds": "Anything small (stand-in)", "drinks": False},
    {"id": "paper", "name": "Scroll paper", "capacity": 3, "only": [], "best": [],
     "holds": "One spell, read once (stand-in)", "drinks": False},
    {"id": "wand", "name": "Wand", "capacity": 4, "only": [], "best": [],
     "holds": "A spell cast again and again (stand-in)", "drinks": False},
]

KIND_WORDS = [("clean", "clean"), ("undead", "clean"), ("mind", "mind"), ("fire", "fire"),
              ("frost", "frost"), ("dark", "dark"), ("life", "life"), ("storm", "storm")]


def slug(name):
    s = name.lower().replace("'", "").replace("’", "")
    return re.sub(r"[^a-z0-9]+", "_", s).strip("_")


def strip_md(text):
    text = re.sub(r"\[([^\]]+)\]\([^)]*\)", r"\1", text)
    return text.replace("**", "").strip()


def section_tables(lines, head):
    """{### section: rows} for every table whose header starts with `head`."""
    out, section, inside = {}, "", False
    for line in lines:
        if line.startswith("### ") or line.startswith("## "):
            section = line.lstrip("#").strip()
            inside = False
            continue
        if line.startswith(head):
            inside = True
            continue
        if not inside or line.startswith("|---"):
            continue
        if not line.startswith("|"):
            inside = False
            continue
        out.setdefault(section, []).append(
            [strip_md(c) for c in line.strip().strip("|").split("|")])
    return out


def bullets(lines, heading):
    """`- **Name** text` bullets under a `## heading`, as {name: text}."""
    out, inside = {}, False
    for line in lines:
        if line.startswith("## "):
            inside = line[3:].strip() == heading
            continue
        m = re.match(r"- \*\*([^*]+)\*\*,?\s*(.*)", line)
        if inside and m:
            out[m.group(1).strip()] = strip_md(m.group(2))
        elif inside and out and line.startswith("  ") and line.strip():
            last = list(out)[-1]
            out[last] += " " + strip_md(line.strip())
    return out


def kinds(text):
    t = text.lower()
    return sorted({k for w, k in KIND_WORDS if w in t})


def record(eid, name, rank, items, does, rule):
    return {
        "id": eid,
        "name": name,
        "rank": rank.lower(),
        "size": SIZE[rank],
        "items": items,
        "on": rule["on"],
        "element": rule["element"],
        "needs": rule["needs"],
        "does": does,
        "powers": rule["powers"],
        "bolt": rule.get("bolt", {}),
        "dark": rule["element"] == "dark",
        "story": rule.get("story", False),
        "colour": rule["colour"],
    }


def main():
    lines = PAGE.read_text().splitlines()
    unknown, records = [], []
    tables = section_tables(lines, "| Enchantment | Rank | What it does")
    for section, items in SECTIONS.items():
        for name, rank, does in tables.get(section, []):
            eid = slug(name)
            rule = ENCHANTMENTS.get(eid)
            if rule is None or rank not in SIZE:
                unknown.append(name)
                continue
            records.append(record(eid, name, rank, items, does, rule))
    dark = bullets(lines, "Dark enchanting")
    for eid, rule in DARK_WORK.items():
        does = dark.get(rule["wiki"])
        if does is None:
            unknown.append(rule["wiki"])
            continue
        does = re.sub(r"^such as [^,]+,\s*", "", does, flags=re.I)
        records.append(record(eid, rule["name"], rule["rank"], rule["items"],
                              does[:1].upper() + does[1:], rule))
    missing = set(ENCHANTMENTS) - {r["id"] for r in records}
    unknown.extend(sorted(missing))
    vessels = []
    for name, capacity, holds in section_tables(lines, "| Vessel | Capacity").get("Vessels", []):
        vid = VESSEL_IDS.get(name, slug(name))
        drinks = not re.match(r"\d", capacity)
        only = "only" in holds.lower()
        ks = kinds(holds)
        vessels.append({
            "id": vid,
            "name": name,
            "capacity": 0 if drinks else int(re.match(r"\d+", capacity).group()),
            "only": ks if only else [],
            "best": [] if only else ks,
            "holds": holds,
            "drinks": drinks,
        })
    vessels.extend(MORE_VESSELS)
    OUT_ENCHANTMENTS.write_text(json.dumps({
        "kind": "enchantment",
        "about": "Enchantments, from the player wiki's magic/enchanting.md (generated by "
        "crates/rpg/data/enchanting_from_wiki.py: do not edit by hand). The wiki gives each "
        "one's name, rank and what it does; the script gives the numbers, the spell effect "
        "knowing it needs, what a scroll or wand of it fires and its colour (STAND-IN).",
        "records": records,
    }, indent=1, ensure_ascii=False) + "\n")
    OUT_VESSELS.write_text(json.dumps({
        "kind": "vessel",
        "about": "What each material can hold, from the player wiki's magic/enchanting.md "
        "(generated by crates/rpg/data/enchanting_from_wiki.py: do not edit by hand); cloth, "
        "leather, scroll paper and wands are STAND-IN.",
        "records": vessels,
    }, indent=1, ensure_ascii=False) + "\n")
    print(f"{len(records)} enchantments -> {OUT_ENCHANTMENTS.relative_to(ROOT)}")
    print(f"{len(vessels)} vessels -> {OUT_VESSELS.relative_to(ROOT)}")
    if unknown:
        print("not matched:", ", ".join(unknown), file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
