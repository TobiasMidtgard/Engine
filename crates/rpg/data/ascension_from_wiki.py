#!/usr/bin/env python3
"""Builds the RPG's Awakening roads and Ascension domains from the player wiki.

    python3 crates/rpg/data/ascension_from_wiki.py      # from the repository root

wiki/src/play/ascension.md has three tables this reads:

* **Awakening** (Road | Catalyst | Where it might be): the eight ways past the human limit.
  ROADS below gives each the gift it leaves (a supernatural ability of its own, with the powers
  the rules read) and the price it asks (a lasting cost, with its powers). The wiki names the
  catalyst and where it might be; the gift and the price are STAND-IN until Tobias writes them.
* **What you can claim** (Path | Concepts): the concepts a path's player might claim.
* **Domains and Sovereignties** (Domain | Early | Late): the six domains the rules know, what
  each does early (from level 81) and late (from level 91). DOMAINS below gives the powers each
  stage turns on, and the path a domain grows from; SOVEREIGN says what its Sovereignty does.

Powers ending in "_scale" multiply (1 is no change); the rest add. engine_rpg::ascension says
what each key does and who reads it.

Writes assets/records/rpg/awakening.json (kind awakening_road) and
assets/records/rpg/domains.json (kind domain) in the engine's records format.
"""

import json
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[3]
PAGE = ROOT / "wiki" / "src" / "play" / "ascension.md"
OUT_ROADS = ROOT / "assets" / "records" / "rpg" / "awakening.json"
OUT_DOMAINS = ROOT / "assets" / "records" / "rpg" / "domains.json"

# road id: (gift name, gift text, gift powers, price name, price text, price powers, colour)
ROADS = {
    "raw_exposure": (
        "Fundament pulse",
        "The raw power that nearly killed you answers when you call: the elements bite less.",
        {"resist_all": 0.15, "mana_regen_scale": 1.3},
        "Fundament-burnt",
        "Healing finds less to hold on to.",
        {"healed_scale": 0.85},
        [1.0, 0.82, 0.45],
    ),
    "the_bond": (
        "The bond",
        "Something old shares its strength with you: blows hardly move you, and the wild knows "
        "its smell on you.",
        {"poise_scale": 1.3, "animals_calm": 1},
        "Bound",
        "When it calls, you answer. It will call. And your own body mends slower for what it gave.",
        {"bond_call": 1, "regen_scale": 0.9},
        [0.45, 0.85, 1.0],
    ),
    "the_core": (
        "Overdrive",
        "The core in your chest runs hot: your blows land harder, and you stand your ground.",
        {"hit_scale": 1.1, "poise_scale": 1.15},
        "A core to keep",
        "Eight kilograms of brass and crystal you carry everywhere; spells find it.",
        {"carry_kg": -8, "magic_harm_scale": 1.3},
        [0.62, 0.74, 1.0],
    ),
    "the_return": (
        "Step back from death",
        "Once a day, a blow that would end you leaves you standing on a breath.",
        {"cheat_death": 1},
        "The Choir's tithe",
        "Something stayed behind when you came back: a tenth of your health.",
        {"health_scale": 0.9},
        [0.75, 0.7, 1.0],
    ),
    "the_forbidden_change": (
        "The hunger",
        "Your blows drink: a fifth of what they deal comes back to you as health.",
        {"drain": 0.2},
        "What fire knows",
        "Fire knows what you are. It burns you half as much again.",
        {"fire_harm_scale": 1.5},
        [1.0, 0.1, 0.12],
    ),
    "the_theft": (
        "A borrowed spark",
        "What was meant for someone else learns faster than you ever did.",
        {"learn_scale": 1.15},
        "Hunted",
        "Its owner wants it back, and knows your face.",
        {"hunted": 1},
        [0.55, 0.22, 1.0],
    ),
    "the_gift": (
        "A maker's mark",
        "You were remade by hands greater than yours: every attribute one higher.",
        {"attributes": 1},
        "Owed",
        "What made you will ask something in return, one day.",
        {"owed": 1},
        [1.0, 0.95, 0.75],
    ),
    "the_craft": (
        "Engineered edge",
        "Your Awakening was built: a frame that carries more and strikes truer.",
        {"carry_kg": 15, "hit_scale": 1.05},
        "Upkeep",
        "The work must be kept up: it spends your mana while it runs.",
        {"mana_regen_scale": 0.8},
        [0.38, 1.0, 0.6],
    ),
}

# domain id: (path it grows from, early powers, late powers, colour)
DOMAINS = {
    "trespass": (
        "Thief", {"opens_locks": 1}, {"no_trespass": 1, "opens_seals": 1}, [0.55, 0.22, 1.0]
    ),
    "possession": ("Thief", {"call_marked": 1}, {"call_from_pockets": 1}, [1.0, 0.8, 0.3]),
    "severance": ("Warrior", {"sever_at_m": 25}, {"sever_bonds": 1}, [0.85, 0.9, 1.0]),
    "the_hunt": ("Warrior", {"quarry_known": 1}, {"quarry_slow_scale": 0.7}, [1.0, 0.35, 0.2]),
    "making": ("Mage", {"craft_anywhere": 1}, {"self_mending": 1}, [0.38, 1.0, 0.6]),
    "endurance": ("Healer", {"fight_regen": 0.02}, {"unfalling": 1}, [1.0, 0.55, 0.2]),
}

# What a Sovereignty of each domain declares, until dawn (STAND-IN words).
SOVEREIGN = {
    "trespass": "A city without borders: every lock here opens to you, and no door keeps you out.",
    "possession": "Whatever lies unattended here is yours, and taking it is no theft.",
    "severance": "No oath sworn here holds: the law forgets what you do here.",
    "the_hunt": "Everyone here is your quarry: you know where each of them is.",
    "making": "Every place here is your workshop.",
    "endurance": "Here you do not fall.",
}


def slug(name):
    s = name.lower().replace("'", "").replace("’", "")
    s = re.sub(r"[^a-z0-9]+", "_", s).strip("_")
    return s


def strip_md(text):
    text = re.sub(r"\[([^\]]+)\]\([^)]*\)", r"\1", text)
    text = re.sub(r"\s*\(see [^)]*\)", "", text)
    return text.replace("**", "").strip()


def table(lines, head):
    """The rows of the table whose header row starts with `head`."""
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
            if out:
                break
            continue
        out.append([strip_md(c) for c in line.strip().strip("|").split("|")])
    return out


def main():
    lines = PAGE.read_text().splitlines()
    roads, unknown = [], []
    for cells in table(lines, "| Road"):
        name, catalyst, where = cells[0], cells[1], cells[2]
        rid = slug(name)
        rule = ROADS.get(rid)
        if rule is None:
            unknown.append(rid)
            continue
        gift, gift_text, gift_powers, price, price_text, price_powers, colour = rule
        roads.append(
            {
                "id": rid,
                "name": name,
                "catalyst": catalyst,
                "where": where,
                "gift": gift,
                "gift_text": gift_text,
                "gift_powers": gift_powers,
                "price": price,
                "price_text": price_text,
                "price_powers": price_powers,
                "colour": colour,
            }
        )
    concepts = {c[0]: [x.strip() for x in c[1].split(",")] for c in table(lines, "| Path")}
    domains = []
    for cells in table(lines, "| Domain"):
        name, early, late = cells[0], cells[1], cells[2]
        did = slug(name)
        rule = DOMAINS.get(did)
        if rule is None:
            unknown.append(did)
            continue
        path, early_powers, late_powers, colour = rule
        domains.append(
            {
                "id": did,
                "name": name,
                "path": path,
                "concepts": concepts.get(path, []),
                "early": early,
                "late": late,
                "early_powers": early_powers,
                "late_powers": late_powers,
                "sovereignty": SOVEREIGN.get(did, ""),
                "colour": colour,
            }
        )
    OUT_ROADS.write_text(
        json.dumps(
            {
                "kind": "awakening_road",
                "about": "The roads past the human limit, from the player wiki's "
                "play/ascension.md (generated by crates/rpg/data/ascension_from_wiki.py: do not "
                "edit by hand). The wiki gives the road, its catalyst and where it might be; the "
                "script's ROADS give its gift and price and the powers each turns on. Gifts and "
                "prices are STAND-IN.",
                "records": roads,
            },
            indent=1,
            ensure_ascii=False,
        )
        + "\n"
    )
    OUT_DOMAINS.write_text(
        json.dumps(
            {
                "kind": "domain",
                "about": "The Ascendant's domains, from the player wiki's play/ascension.md "
                "(generated by crates/rpg/data/ascension_from_wiki.py: do not edit by hand). The "
                "wiki gives what each does early and late and the concepts a path may claim; the "
                "script gives the powers each stage turns on and its Sovereignty (STAND-IN).",
                "records": domains,
            },
            indent=1,
            ensure_ascii=False,
        )
        + "\n"
    )
    print(f"{len(roads)} roads -> {OUT_ROADS.relative_to(ROOT)}")
    print(f"{len(domains)} domains -> {OUT_DOMAINS.relative_to(ROOT)}")
    if unknown:
        print("in the wiki, no rule yet:", ", ".join(unknown), file=sys.stderr)
    missing = sorted(set(ROADS) - {r["id"] for r in roads}) + sorted(
        set(DOMAINS) - {d["id"] for d in domains}
    )
    if missing:
        print("rules the wiki no longer has:", ", ".join(missing), file=sys.stderr)


if __name__ == "__main__":
    main()
