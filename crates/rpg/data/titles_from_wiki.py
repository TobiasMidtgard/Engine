#!/usr/bin/env python3
"""Builds the RPG's title records from the player wiki's titles page.

    python3 crates/rpg/data/titles_from_wiki.py      # from the repository root

Every row of a table in wiki/src/play/titles.md (Title, Earned by, Power) is a title: its name,
the group it is listed under, and the wiki's words for how it is earned and what it does. The
wiki says what; RULES below says how the game counts it: the deed counted (`deed`, a counter in
`engine_rpg::titles::Deeds`), how many of it earn the title (`count`), and the powers the game's
rules read while it is worn (`powers`: a key and a number; see `engine_rpg::titles` for what
each key does and who reads it). A title the wiki adds and RULES doesn't know yet is earned only
by the story (`rpg.grant_title`), and the script says so.

Writes assets/records/rpg/titles.json in the engine's records format.
"""

import json
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[3]
PAGE = ROOT / "wiki" / "src" / "play" / "titles.md"
OUT = ROOT / "assets" / "records" / "rpg" / "titles.json"

# id: (deed, count, powers). Powers ending in "_scale" multiply (1 is no change); the rest add.
RULES = {
    # Stealth and thievery
    "unseen_guest": ("infiltrations", 25, {"sighting_scale": 1.5, "servants_assume": 1}),
    "vault_eater": ("vaults", 1, {"weak_points": 1}),
    "light_fingers": ("pockets", 100, {"mark_aware_scale": 0.7, "forget_scale": 1.5}),
    "the_ghost_of_knot_square": ("manhunts_escaped", 1, {"crowd_trail_scale": 0.5}),
    "ten_faces": ("faces", 10, {"disguise_hold": 0.1}),
    "rooftop_saint": ("roof_crossings", 1, {"climb_stamina_scale": 0.75}),
    # Combat
    "army_of_one": ("armies", 1, {"surrounded_cut": 0.1, "weak_flee": 1}),
    "the_one_who_did_not_fall": ("breakthroughs", 1, {"fall_safe_m": 15}),
    "duellist_of_the_circuit": ("tournaments", 1, {"duel": 1}),
    "shield_of_the_weak": ("protected", 100, {"ward_allies": 0.15}),
    "bonebreaker": ("guards_broken", 100, {"block_hesitate": 1}),
    "mercys_hand": ("subdued", 100, {"bounty_fall_scale": 2.0, "lawful": 1}),
    # Magic
    "spill_walker": ("spills", 12, {"spill_harm_scale": 0.5}),
    "lightbringer": ("wounds_healed", 1000, {"heal_scale": 1.2}),
    "stormcaller": ("storm_lightning", 100, {"storm_cost_scale": 0.75}),
    "grave_friend": ("dead_raised", 100, {"undead_hesitate": 1}),
    "unwritten": ("memories_erased", 100, {"forget_you_scale": 1.25}),
    "pact_breaker": ("pacts_broken", 1, {"pact_wary": 1}),
    # The world
    "breaker_of_chains": ("freed", 10, {"restraint_resist": 1}),
    "friend_of_the_chorus": ("chorus_trust", 1, {"animals_calm": 1}),
    "sealbearer": ("glass_seal", 1, {"seal_gates": 1}),
    "keeper_of_the_unbarred_night": ("sheltered", 10, {"sanctuary": 1}),
    "writ_proof": ("writs_survived", 3, {"writ_price_scale": 3.0}),
    "godslayer": ("gods_slain", 1, {"gods_know": 1}),
}

# What people near you say when you earn one: stand-ins until Tobias writes them.
REACTS = [
    "That's {them}. {Title}, they call them now.",
    "Is that... {Title}? Here?",
    "Mind yourself. That's {Title}.",
]


def slug(name):
    s = name.lower().replace("'", "").replace("’", "")
    s = re.sub(r"[^a-z0-9]+", "_", s).strip("_")
    return s


def strip_md(text):
    text = re.sub(r"\[([^\]]+)\]\([^)]*\)", r"\1", text)
    return text.replace("**", "").strip()


def rows(path):
    """(section, [cells]) for every row of every Title table."""
    out, section, inside = [], "", False
    for line in path.read_text().splitlines():
        if line.startswith("## "):
            section = line[3:].strip()
            inside = False
            continue
        if line.startswith("| Title"):
            inside = True
            continue
        if not inside:
            continue
        if line.startswith("|---"):
            continue
        if not line.startswith("|"):
            inside = False
            continue
        cells = [strip_md(c) for c in line.strip().strip("|").split("|")]
        out.append((section, cells))
    return out


def main():
    records, unknown = [], []
    for section, cells in rows(PAGE):
        if len(cells) < 3:
            continue
        name, earned, power = cells[0], cells[1], cells[2]
        tid = slug(name)
        rule = RULES.get(tid)
        if rule is None:
            unknown.append(tid)
            deed, count, powers = "", 0, {}
        else:
            deed, count, powers = rule
        records.append(
            {
                "id": tid,
                "name": name,
                "group": section,
                "earned_by": earned,
                "power": power,
                "deed": deed,
                "count": count,
                "powers": powers,
                "reacts": REACTS,
            }
        )
    missing = sorted(set(RULES) - {r["id"] for r in records})
    doc = {
        "kind": "title",
        "about": "Titles from the player wiki's play/titles.md (generated by "
        "crates/rpg/data/titles_from_wiki.py: do not edit by hand). The wiki gives the name, how "
        "it is earned and its power; the script's RULES give the deed the game counts, how many "
        "earn it, and the powers its rules read while it is worn. The reactions are STAND-IN.",
        "records": records,
    }
    OUT.write_text(json.dumps(doc, indent=1, ensure_ascii=False) + "\n")
    print(f"{len(records)} titles -> {OUT.relative_to(ROOT)}")
    if unknown:
        print("story only (no rule yet):", ", ".join(unknown), file=sys.stderr)
    if missing:
        print("rules for titles the wiki no longer has:", ", ".join(missing), file=sys.stderr)


if __name__ == "__main__":
    main()
