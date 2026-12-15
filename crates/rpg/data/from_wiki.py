#!/usr/bin/env python3
"""Builds the RPG's base records (skills, items, origins, keepsakes, loot, factions) from the player wiki.

The wiki (wiki/src/play/*.md, wiki/src/items/*.md) is the design; this script turns its tables
into the JSON the `engine_rpg` crate embeds, so the game and the wiki say the same numbers.
Numbers the wiki leaves open (a potion's weight, a tool's price) are filled in here, marked in
the item's `note`.

    python3 crates/rpg/data/from_wiki.py      # from the repository root

Writes assets/records/rpg/{skills,items,recipes,origins,keepsakes,loot,factions,outlooks}.json, the engine's records
format (`{"kind": "item", "records": [...]}`, engine_world::records), so mods override them
field by field through the plugin load order.
"""

import json
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[3]
WIKI = ROOT / "wiki" / "src"
OUT = ROOT / "assets" / "records" / "rpg"


def slug(name):
    s = name.lower().replace("'", "").replace("’", "")
    s = re.sub(r"[^a-z0-9]+", "_", s).strip("_")
    return s


def strip_md(text):
    text = re.sub(r"\[([^\]]+)\]\([^)]*\)", r"\1", text)
    return text.replace("**", "").strip()


def rows(path, header_start):
    """The rows of the first table whose header row starts with `header_start`, as cell lists."""
    lines = (WIKI / path).read_text().splitlines()
    out, inside = [], False
    for line in lines:
        if not inside:
            if line.startswith("| " + header_start):
                inside = True
            continue
        if line.startswith("|---"):
            continue
        if not line.startswith("|"):
            break
        out.append([strip_md(c) for c in line.strip().strip("|").split("|")])
    if not out:
        sys.exit(f"{path}: no table starting with {header_start!r}")
    return out


def all_tables(path, header_start):
    """Every table whose header starts with `header_start`."""
    lines = (WIKI / path).read_text().splitlines()
    out, inside = [], False
    for line in lines:
        if line.startswith("| " + header_start):
            inside = True
            continue
        if inside:
            if line.startswith("|---"):
                continue
            if not line.startswith("|"):
                inside = False
                continue
            out.append([strip_md(c) for c in line.strip().strip("|").split("|")])
    return out


def chits(text):
    """'3 chits', '8 marks', '4 ascents' -> chits; None for not for sale."""
    m = re.match(r"\s*([\d.]+)\s*(chit|mark|ascent)", text)
    if not m:
        return None
    n = float(m.group(1))
    return int(round(n * {"chit": 1, "mark": 10, "ascent": 100}[m.group(2)]))


def kg(text):
    m = re.match(r"\s*([\d.]+)\s*kg", text)
    return float(m.group(1)) if m else 0.0


def num(text):
    m = re.match(r"\s*([\d.]+)", text)
    return float(m.group(1)) if m else 0.0


def secs(text):
    m = re.search(r"([\d.]+)\s*s", text)
    return float(m.group(1)) if m else 0.0


def metres(text):
    m = re.search(r"([\d.]+)\s*m\b", text)
    return float(m.group(1)) if m else 0.0


# ---------------------------------------------------------------- skills

GROUPS = [
    ("Combat skills", "combat"),
    ("Body skills", "body"),
    ("Stealth skills", "stealth"),
    ("Social skills", "social"),
    ("Craft skills", "craft"),
    ("Piloting", "piloting"),
]

# The attribute each skill leans on (wiki attributes.md "What it raises"), for the UI and for
# breakthrough checks; and how fast it learns against the default (combat skills see many uses).
ATTRIBUTE = {
    "one_handed_blades": "agility", "daggers": "agility", "axes": "strength", "maces": "strength",
    "spears": "strength", "two_handed_blades": "strength", "great_axes_and_hammers": "strength",
    "shields": "endurance", "bows": "perception", "firearms": "perception", "unarmed": "strength",
    "off_hand": "agility", "athletics": "endurance", "acrobatics": "agility",
    "climbing": "strength", "light_armour": "agility", "heavy_armour": "endurance",
    "riding": "agility", "sneak": "agility", "lockcraft": "agility", "pickpocket": "agility",
    "sleight_of_hand": "agility", "disguise": "presence", "persuasion": "presence",
    "deception": "presence", "intimidation": "presence", "trade": "presence",
    "smithing": "strength", "enchanting": "attunement", "alchemy": "perception",
    "engineering": "perception", "animal_handling": "presence", "cooking": "perception",
    "piloting": "perception",
}


def perk(text, rank):
    text = text.strip()
    m = re.match(r"([^:]+):\s*(.*)", text)
    if m and rank != "ascended":
        name, what = m.group(1).strip(), m.group(2).strip()
    else:
        name, what = ("Ascended" if rank == "ascended" else text), text
    return {"id": slug(name), "name": name, "text": what}


def choice(text):
    parts = re.split(r"\)\s+or\s+", text)
    if len(parts) == 2:
        parts[0] += ")"
    else:
        parts = [p.strip() for p in text.split(" or ")]
    out = []
    for p in parts:
        m = re.match(r"([^(]+?)\s*\((.*)\)\s*$", p.strip())
        if m:
            out.append({"id": slug(m.group(1)), "name": m.group(1).strip(), "text": m.group(2)})
        else:
            out.append({"id": slug(p), "name": p.strip(), "text": p.strip()})
    return out


def skills():
    text = (WIKI / "play/skills.md").read_text()
    out = []
    for title, group in GROUPS:
        section = text.split("## " + title, 1)[1]
        section = section.split("\n## ", 1)[0]
        for line in section.splitlines():
            if not line.startswith("| **"):
                continue
            cells = [strip_md(c) for c in line.strip().strip("|").split("|")]
            name = cells[0]
            sid = slug(name)
            out.append({
                "id": sid,
                "name": name,
                "group": group,
                "attribute": ATTRIBUTE[sid],
                "perks": {
                    "apprentice": perk(cells[1], "apprentice"),
                    "adept": choice(cells[2]),
                    "expert": perk(cells[3], "expert"),
                    "master": choice(cells[4]),
                    "ascended": perk(cells[5], "ascended"),
                },
            })
    magic = text.split("## Magic skills", 1)[1]
    ranks = {r[0]: r for r in rows("play/skills.md", "Rank | Spell complexity")}
    for cells in rows("play/skills.md", "Subclass"):
        name = cells[0]
        branches = [b.strip() for b in cells[2].split(",")]
        def rank_perk(rank, pid):
            r = ranks[rank]
            return {
                "id": pid,
                "name": f"{rank} caster",
                "text": f"Spells up to complexity {r[1]}; fizzles {r[2].lower()}",
            }
        out.append({
            "id": slug(name),
            "name": name,
            "group": "magic",
            "attribute": "attunement",
            "dark": cells[1] == "Dark",
            "branches": branches,
            "perks": {
                "apprentice": rank_perk("Apprentice", "apprentice_caster"),
                "adept": [],
                "expert": rank_perk("Expert", "expert_caster"),
                "master": [],
                "ascended": {"id": "ascended", "name": "Ascended",
                             "text": "Spells up to complexity 16, 20 and 25; never fizzles"},
            },
        })
    assert len(out) == 42, f"the wiki lists 42 skills, found {len(out)}"
    return out


# ---------------------------------------------------------------- items

KIND = {
    "One-handed blades": ("OneHandedBlade", "one_handed_blades"),
    "Daggers": ("Dagger", "daggers"),
    "Axes": ("Axe", "axes"),
    "Maces": ("Mace", "maces"),
    "Spears": ("Spear", "spears"),
    "Two-handed blades": ("TwoHandedBlade", "two_handed_blades"),
    "Great axes and hammers": ("TwoHandedAxe", "great_axes_and_hammers"),
    "Shields": ("Shield", "shields"),
    "Spell foci": ("SpellFocus", None),
    "Torches": ("Torch", "maces"),
    "Bows": ("Bow", "bows"),
    "Firearms": ("Firearm", "firearms"),
    "Unarmed": ("None", "unarmed"),
}

DAMAGE_KIND = {"Cut": "Slash", "Pierce": "Pierce", "Crush": "Blunt", "Fire": "Fire"}


def damage_kinds(text):
    kinds = []
    for word in re.split(r"[;,]", text):
        w = word.strip()
        if w in DAMAGE_KIND and DAMAGE_KIND[w] not in kinds:
            kinds.append(DAMAGE_KIND[w])
    return kinds


def special(text):
    parts = text.split(";", 1)
    return parts[1].strip() if len(parts) > 1 else ""


def weapon(cells, two_handed):
    name, kind = cells[0], cells[1]
    cls, skill = KIND[kind]
    item = {
        "id": slug(name.replace(", held in both hands", "")),
        "name": name.replace(", held in both hands", " (both hands)"),
        "category": "weapon",
        "type": kind,
        "class": cls,
        "skill": skill,
        "slots": ["main_hand"],
        "two_handed": two_handed,
        "damage": num(cells[2]),
        "damage_kinds": damage_kinds(cells[3]),
        "poise_damage": num(cells[4]),
        "stamina": num(cells[5]),
        "swing_s": secs(cells[6]),
        "reach_m": metres(cells[7]),
        "weight_kg": kg(cells[8]),
        "value_chits": chits(cells[9]) or 0,
        "rarity": "Common",
    }
    if "Fire" in cells[2]:
        item["fire_damage"] = num(cells[2].split("and")[1])
    if special(cells[3]):
        item["effect"] = special(cells[3])
    return item


def items():
    out = {}

    def add(item):
        item.setdefault("stack", 1)
        out[item["id"]] = {**out.get(item["id"], {}), **item}

    for cells in rows("items/weapons.md", "Weapon | Kind | Damage | Type | Poise"):
        if cells[0] == "Fists":
            continue
        add(weapon(cells, False))
    tables = all_tables("items/weapons.md", "Weapon | Kind | Damage | Type | Poise")
    one = rows("items/weapons.md", "Weapon | Kind | Damage | Type | Poise")
    for cells in tables[len(one):]:
        add(weapon(cells, True))
    if "spear" in out:
        out["spear"]["slots"] = ["main_hand"]
    for cells in rows("items/weapons.md", "Shield | Blocks"):
        add({
            "id": slug(cells[0]), "name": cells[0], "category": "shield", "type": "Shields",
            "class": "Shield", "skill": "shields", "slots": ["off_hand"],
            "block": num(cells[1]) / 100.0, "stability": num(cells[2]),
            "damage": num(cells[3]), "damage_kinds": ["Blunt"],
            "effect": special(cells[3]) or None,
            "weight_kg": kg(cells[4]), "value_chits": chits(cells[5]) or 0, "rarity": "Common",
        })
    for cells in rows("items/weapons.md", "Weapon | Damage | Type | Draw"):
        name = cells[0]
        thrown = name in ("Throwing knife", "Javelin")
        cls, skill = (("Dagger", "daggers") if name == "Throwing knife" else
                      ("Spear", "spears") if name == "Javelin" else
                      ("Bow", "bows") if "bow" in name.lower() else ("Firearm", "firearms"))
        item = {
            "id": slug(name), "name": name, "category": "weapon",
            "type": {"Dagger": "Daggers", "Spear": "Spears", "Bow": "Bows",
                     "Firearm": "Firearms"}[cls],
            "class": cls, "skill": skill, "slots": ["main_hand"],
            "two_handed": cls in ("Bow", "Firearm"),
            "damage": num(cells[1]), "damage_kinds": damage_kinds(cells[2]),
            "range_m": metres(cells[4]), "weight_kg": kg(cells[5]),
            "value_chits": chits(cells[6]) or 0, "rarity": "Common",
        }
        if "reload" in cells[3] or cls == "Firearm":
            item["reload_s"] = secs(cells[3])
        elif not thrown:
            item["draw_s"] = secs(cells[3])
        if thrown:
            item["thrown"] = True
            item["stack"] = 20
        if name == "Powder pistol":
            item["two_handed"] = False
        add(item)
    for cells in rows("items/weapons.md", "Focus | Spell power"):
        name = cells[0]
        two = "two hands" in cells[2]
        add({
            "id": slug(name), "name": name, "category": "focus", "type": "Spell foci",
            "class": "SpellFocus", "skill": None,
            "slots": ["ring"] if name == "Ring" else ["off_hand"],
            "two_handed": two,
            "spell_power": num(cells[1].lstrip("+")) / 100.0,
            "fizzle": -num(cells[2].lstrip("−-")) / 100.0 if cells[2][:1] in "−-" else 0.0,
            "effect": cells[2] if cells[2][:1] not in "−-" or ";" in cells[2] or "," in cells[2]
            else None,
            "weight_kg": kg(cells[3]), "value_chits": chits(cells[4]) or 0, "rarity": "Common",
        })
        if "8 Crush" in cells[2]:
            out[slug(name)]["damage"] = 8
            out[slug(name)]["damage_kinds"] = ["Blunt"]
    for name, price, effect in (("Arrow", 1, None),
                                ("Bodkin arrow", 3, "Ignores a quarter of armour"),
                                ("Broadhead arrow", 5, "Wounds bleed")):
        add({"id": slug(name), "name": name, "category": "ammo", "type": "Arrows",
             "weight_kg": 0.05, "value_chits": price, "stack": 999, "effect": effect,
             "rarity": "Common"})
    for cells in rows("items/weapons.md", "Weapon | Kind | Damage | What makes it special"):
        name, kind = cells[0], cells[1]
        cls, skill = KIND[kind]
        iid = slug(name)
        base = out.get(iid, {})
        value = chits(cells[5])
        item = {
            "id": iid, "name": name, "category": "shield" if cls == "Shield" else "weapon",
            "type": kind, "class": cls, "skill": skill,
            "slots": ["off_hand"] if cls == "Shield" else ["main_hand"],
            "damage": num(cells[2]), "effect": cells[3], "where": cells[4],
            "value_chits": value or 0, "rarity": "Fine",
        }
        if value is None:
            item["for_sale"] = False
        for k in ("damage_kinds", "poise_damage", "stamina", "swing_s", "reach_m",
                  "weight_kg", "two_handed", "block", "stability", "range_m", "reload_s"):
            if k in base:
                item[k] = base[k]
        # Fill what the notable table leaves out from the plain weapon of its kind.
        like = {"Spears": "short_spear", "Daggers": "dirk", "Great axes and hammers": "maul",
                "Bows": "hunting_bow", "One-handed blades": "arming_sword",
                "Unarmed": "brass_knuckles", "Shields": "round_shield",
                "Firearms": "powder_carbine"}[kind]
        for k, v in out[like].items():
            if k not in item and k not in ("id", "name", "effect", "where", "note"):
                item[k] = v
        if iid == "ruthven_round_shield":
            item.update(block=0.70, weight_kg=1.0)
        if iid == "wardens_tower_shield":
            item.update(block=0.95, weight_kg=7.0, stability=70)
        if iid == "impulse_maul":
            item["damage_kinds"] = ["Blunt"]
        add(item)
    for cells in rows("items/weapons.md", "Weapon | Kind | Damage | Carried by"):
        name, kind = cells[0], cells[1]
        cls, skill = KIND[kind]
        like = {"Two-handed blades": "greatsword", "One-handed blades": "arming_sword",
                "Great axes and hammers": "great_axe"}[kind]
        item = {k: v for k, v in out[like].items() if k not in ("id", "name", "effect")}
        item.update({
            "id": slug(name), "name": name, "type": kind, "class": cls, "skill": skill,
            "damage": num(cells[2]) if cells[2][:1].isdigit() else 0,
            "where": cells[3], "value_chits": 0, "for_sale": False, "rarity": "Storied",
            "unique": True,
        })
        add(item)

    # Armour: seven pieces in four weights (armour.md "Numbers").
    share = {"head": 0.10, "neck": 0.06, "body": 0.35, "arms": 0.15, "hands": 0.06,
             "legs": 0.18, "feet": 0.10}
    sets = {  # weight class -> (set kg, set chits, set poise)
        "Clothing": (3.0, 40, 0), "Light": (8.0, 55, 5), "Medium": (15.0, 250, 15),
        "Heavy": (26.0, 1200, 30),
    }
    looks = {
        ("Clothing", "head"): {"headgear": "hood"},
        ("Light", "head"): {"headgear": "hood"},
        ("Medium", "head"): {"headgear": "mail_coif"},
        ("Heavy", "head"): {"headgear": "mail_coif"},
        ("Light", "body"): {"top": "gambeson", "top_color": [0.16, 0.11, 0.07]},
        ("Medium", "body"): {"top": "mail", "top_color": [0.12, 0.1, 0.08]},
        ("Heavy", "body"): {"top": "mail", "top_color": [0.09, 0.09, 0.1]},
        ("Light", "legs"): {"bottom": "hose", "bottom_color": [0.07, 0.05, 0.035]},
        ("Medium", "legs"): {"bottom": "hose", "bottom_color": [0.05, 0.045, 0.04]},
        ("Heavy", "legs"): {"bottom": "hose", "bottom_color": [0.05, 0.05, 0.055]},
    }
    for cells in rows("items/armour.md", "Piece | Covers"):
        piece = cells[0].lower()
        for col, weight in ((2, "Clothing"), (3, "Light"), (4, "Medium"), (5, "Heavy")):
            for variant in cells[col].split(";"):
                m = re.match(r"\s*(\d+)\s*(?:\(([^)]+)\))?", variant)
                rating = int(m.group(1))
                label = m.group(2) or f"{weight.lower()} {piece}"
                if weight == "Clothing" and not m.group(2):
                    continue  # bare skin; the clothes slot covers it
                set_kg, set_chits, set_poise = sets[weight]
                f = share[piece]
                name = label[0].upper() + label[1:]
                item = {
                    "id": slug(name) if weight != "Clothing" else slug("plain " + label),
                    "name": name if weight != "Clothing" else "Plain " + label,
                    "category": "clothing" if weight == "Clothing" else "armour",
                    "type": weight, "slots": [piece],
                    "armour": {"weight": weight, "rating": rating,
                               "poise": round(set_poise * f, 1)},
                    "weight_kg": round(set_kg * f, 2),
                    "value_chits": max(1, int(round(set_chits * f))),
                    "rarity": "Common",
                }
                look = looks.get((weight, piece))
                if look:
                    item["look"] = look
                if item["id"] in out:  # the mail coif covers head and neck
                    item["slots"] = out[item["id"]]["slots"] + [piece]
                    item["weight_kg"] = round(item["weight_kg"] + out[item["id"]]["weight_kg"],
                                              2)
                    item["look"] = out[item["id"]].get("look", look)
                if label == "brigandine":
                    item["weight_kg"] = round(item["weight_kg"] * 1.15, 2)
                    item["value_chits"] = int(item["value_chits"] * 1.3)
                    item["look"] = {"top": "gambeson", "top_color": [0.2, 0.05, 0.04]}
                add(item)
    for cells in rows("items/armour.md", "Armour | Weight | Rating"):
        name, weight = cells[0], cells[1]
        value = chits(cells[5])
        rating = re.findall(r"\d+", cells[2])
        item = {
            "id": slug(name), "name": name,
            "category": "clothing" if weight == "Clothing" else "armour",
            "type": weight, "effect": cells[3], "where": cells[4],
            "value_chits": value or 0, "rarity": "Fine",
        }
        if value is None:
            item["for_sale"] = False
            if cells[5] == "Storied":
                item["rarity"] = "Storied"
        lower = name.lower()
        if weight == "Head":
            item.update(type="Clothing", slots=["head"], weight_kg=0.4,
                        armour={"weight": "Clothing", "rating": int(rating[0]), "poise": 0},
                        look={"headgear": "hood"})
        elif "cloak" in lower:
            item.update(slots=["back"], weight_kg=2.0,
                        armour={"weight": weight, "rating": int(rating[0]), "poise": 0})
        elif "set" in lower or "plate" in lower:
            w = {"Clothing": 3.0, "Medium": 12.0, "Heavy": 24.0}[weight]
            item.update(slots=["body", "arms", "legs", "head", "hands", "feet", "neck"],
                        weight_kg=w,
                        armour={"weight": weight, "rating": int(rating[0]),
                                "rating_elsewhere": int(rating[-1]),
                                "poise": {"Clothing": 0, "Medium": 15, "Heavy": 30}[weight]})
            item["look"] = {"top": "mail" if weight != "Clothing" else "shirt",
                            "bottom": "hose", "headgear": "mail_coif" if weight != "Clothing"
                            else "none"}
        else:
            w = {"Clothing": 1.5, "Light": 3.0, "Medium": 7.0}[weight]
            item.update(slots=["body"], weight_kg=w,
                        armour={"weight": weight, "rating": int(rating[0]),
                                "poise": {"Clothing": 0, "Light": 2, "Medium": 6}[weight]})
            item["look"] = {"top": {"Clothing": "shirt", "Light": "gambeson",
                                    "Medium": "mail"}[weight]}
        if "Sneak +" in cells[3]:
            item["sneak"] = int(re.search(r"Sneak \+(\d+)", cells[3]).group(1))
        for el, word in (("Fire", "fire"), ("Frost", "frost"), ("Storm", "storm")):
            m = re.search(el + r" −(\d+)%", cells[3])
            if m:
                item.setdefault("resist", {})[word] = int(m.group(1)) / 100.0
            if f"{el} and Frost halved" in cells[3] or (el == "Fire" and "Fire and Frost halved"
                                                         in cells[3]):
                item.setdefault("resist", {}).update(fire=0.5, frost=0.5)
        add(item)

    # Potions, poisons and brews (potions-and-poisons.md): weights and prices by rarity.
    price = {"Common": 15, "Fine": 60, "Masterwork": 250}
    use = {
        "mending_draught": {"heal": 25, "over_s": 30},
        "healing_potion": {"heal": 60, "over_s": 4},
        "clarity": {"mana": 50},
        "second_wind": {"stamina": 1000},
        "ash_water": {"heal": 20, "over_s": 10},
    }
    for header, category in (("Potion | Rarity | What it does |", "potion"),
                             ("Poison | Rarity", "poison")):
        for table in [all_tables("items/potions-and-poisons.md", header.rstrip(" |"))]:
            for cells in table:
                name, rarity = cells[0], cells[1]
                iid = slug(name)
                item = {
                    "id": iid, "name": name, "category": category, "type": category.title(),
                    "effect": cells[2] + (f" ({cells[3]})" if len(cells) > 3 else ""),
                    "weight_kg": 0.3, "value_chits": price[rarity], "rarity": rarity,
                    "stack": 99, "note": "weight and price filled in by from_wiki.py",
                }
                if iid in use:
                    item["use"] = use[iid]
                add(item)

    # Tools and gear (tools.md).
    tool_kg = {"rope": 2.0, "grapple": 1.5, "pry_bar": 1.5, "bedroll_and_tent": 4.0,
               "folding_glider": 3.5, "climbing_claws": 1.0, "zipline_trolley": 1.2,
               "tether_bolts": 1.0, "field_alchemy_kit": 2.0, "healers_satchel": 1.0,
               "dark_lantern": 1.0, "signal_lamp": 1.2, "spyglass": 0.6,
               "hushwalker_boots": 1.0, "raft_hook": 2.0, "disguise_kit": 1.5,
               "forgers_kit": 1.0, "lockpicks": 0.1}
    tool_price = {"Common": 20, "Fine": 80, "Masterwork": 400}
    for cells in all_tables("items/tools.md", "Tool | Rarity"):
        name, rarity = cells[0], cells[1]
        iid = slug(name)
        add({
            "id": iid, "name": name, "category": "tool", "type": "Tool",
            "effect": cells[2], "weight_kg": tool_kg.get(iid, 0.5),
            "value_chits": tool_price[rarity], "rarity": rarity,
            "stack": 20 if iid in ("lockpicks", "smoke_jar", "tether_bolts", "noisemaker")
            else 1,
            "note": "weight and price filled in by from_wiki.py",
        })

    # Materials (materials.md).
    mat_price = {"hushstone": 20, "stormglass": 100, "basin_glass": 2000, "glow": 50,
                 "patternwork_tiles": 30, "brinewing_scale": 200, "avarren_heartwood": 100,
                 "marrowfruit": 5, "lamplight_moss": 20, "cloudwater": 3, "silver": 10,
                 "gold": 100, "bone": 1, "soul_gems": 500}
    for cells in rows("items/materials.md", "Material | From"):
        name = cells[0]
        iid = slug(name)
        add({
            "id": iid, "name": name, "category": "material", "type": "Rare material",
            "effect": cells[2], "where": cells[1], "capacity": cells[3],
            "weight_kg": 0.5, "value_chits": mat_price[iid],
            "rarity": "Exotic" if mat_price[iid] >= 100 else "Fine", "stack": 99,
            "note": "weight and price filled in by from_wiki.py",
        })
    for name, price_, w in (("Iron ingot", 5, 1.0), ("Steel ingot", 10, 1.0),
                            ("Timber", 2, 2.0), ("Leather", 6, 0.8), ("Marsh fibre", 4, 0.3),
                            ("Fungal cloth", 8, 0.3), ("Blackwater lacquer", 15, 0.5),
                            ("Herbs", 2, 0.1)):
        add({"id": slug(name), "name": name, "category": "material", "type": "Material",
             "weight_kg": w, "value_chits": price_, "rarity": "Common", "stack": 99})

    # Money in the world: picked up into the purse.
    add({"id": "chit", "name": "Chit", "category": "money", "type": "Money",
         "weight_kg": 0.0, "value_chits": 1, "stack": 1000000, "rarity": "Common"})

    # Origin kits and keepsakes (character-creation.md); stats from the nearest wiki item.
    def like(base, **kw):
        item = {k: v for k, v in out[base].items() if k not in ("effect", "where", "note")}
        item.update(kw)
        item["rarity"] = "Common"
        add(item)

    def thing(iid, name, category="misc", w=0.5, v=2, **kw):
        add({"id": iid, "name": name, "category": category, "type": category.title(),
             "weight_kg": w, "value_chits": v, "rarity": "Common", **kw})

    def clothes(iid, name, top, top_color, bottom="trousers", bottom_color=None, v=20, w=2.0,
                **kw):
        look = {"top": top, "top_color": top_color, "bottom": bottom}
        if bottom_color:
            look["bottom_color"] = bottom_color
        for k in ("accent", "accent_on"):
            if k in kw:
                look[k] = kw.pop(k)
        add({"id": iid, "name": name, "category": "clothing", "type": "Clothing",
             "slots": ["clothes"], "armour": {"weight": "Clothing", "rating": 2, "poise": 0},
             "weight_kg": w, "value_chits": v, "rarity": "Common", "look": look, **kw})

    clothes("work_clothes", "Work clothes", "shirt", [0.16, 0.12, 0.07], "trousers",
            [0.06, 0.05, 0.035])
    clothes("grooms_coat", "Groom's coat", "gambeson", [0.1, 0.07, 0.04], v=40)
    clothes("good_coat", "One good coat", "gambeson", [0.03, 0.04, 0.09], "hose",
            [0.02, 0.02, 0.03], v=120)
    clothes("servants_livery", "Servant's livery", "shirt", [0.5, 0.47, 0.4], "trousers",
            [0.03, 0.03, 0.04], v=60, accent=[0.35, 0.03, 0.05], accent_on="collar",
            disguise={"what": "servant", "base": 0.5})
    clothes("sand_veil", "Sand veil", "shirt", [0.45, 0.38, 0.26], v=30,
            effect="Keeps glass dust and noon sun off the face")
    like("short_spear", id="pitchfork", name="Pitchfork", damage=14, value_chits=15,
         weight_kg=2.0, two_handed=True, reach_m=1.8)
    like("kitchen_knife", id="gutting_knife", name="Gutting knife", damage=6, value_chits=8)
    like("club", id="broom", name="Broom", damage=5, poise_damage=8, value_chits=3,
         reach_m=1.2, weight_kg=0.9)
    like("staff", id="pilgrims_staff", name="Pilgrim's staff", spell_power=0.05,
         fizzle=-0.05, damage=8, damage_kinds=["Blunt"], value_chits=12,
         effect="A walking staff the faiths of Orath bless; it steadies a spell a little")
    like("short_bow", id="training_bow", name="Training bow", damage=16, value_chits=25)
    like("hook_knife", id="moss_knife", name="Moss knife", damage=7, value_chits=10)
    like("hook_knife", id="feed_hook", name="Feed hook", damage=6, value_chits=6,
         effect="For dragging feed sacks and opening rookery gates")
    like("maul", id="haulers_maul", name="Hauler's maul", damage=26, value_chits=60)
    like("short_spear", id="lamplighters_pole", name="Lamplighter's pole", damage=8,
         damage_kinds=["Blunt"], poise_damage=10, value_chits=10, two_handed=True,
         reach_m=2.4, effect="Lights and snuffs lamps three floors up")
    thing("hand_wraps", "Hand wraps", "clothing", 0.1, 3, slots=["hands"],
          armour={"weight": "Clothing", "rating": 1, "poise": 0},
          effect="Fists hit a little harder and hurt a little less")
    thing("porters_harness", "Porter's harness", "clothing", 1.5, 15, slots=["back"],
          carry_bonus_kg=15.0, effect="Carry 15 kg more")
    thing("cracked_clay_seal", "Cracked Clay Seal", "document", 0.05, 0,
          effect="A Registry number nobody will honour", quest=True)
    thing("festival_bread", "Festival bread", "food", 0.3, 2, stack=20,
          use={"heal": 10, "over_s": 60}, effect="Orath's festival loaf")
    thing("discharge_papers", "Discharge papers", "document", 0.05, 0,
          effect="\"Unfit\", stamped by the Crown Companies", quest=True)
    thing("gleaners_sack", "Gleaner's sack", "clothing", 0.4, 5, slots=["back"],
          carry_bonus_kg=8.0, effect="Carry 8 kg more")
    thing("lamplight_cap", "Lamplight cap", "food", 0.05, 6, stack=99,
          use={"heal": 5, "over_s": 30}, effect="A glowing mushroom from Rillvault's warrens")
    thing("brinewing_feather", "Brinewing feather", "keepsake", 0.02, 30,
          effect="Animals start one step calmer around you")
    thing("hushstone_chip", "Hushstone chip", "material", 0.2, 10, stack=99,
          effect="Drinks a little of any spell near it")
    thing("tilers_kit", "Tiler's kit", "tool", 2.5, 40,
          effect="Trowel, lifter and grout for Patternwork tiles")
    thing("cracked_pattern_tile", "Cracked pattern tile", "material", 0.4, 15,
          effect="Still hums when you hold it to a wall", quest=True)
    thing("sieve", "Sieve", "tool", 0.6, 5)
    thing("nest_metal", "Pinch of nest-metal", "material", 0.01, 25, stack=99,
          effect="Latticeback-sifted metal dust from the Sifting Basin")
    thing("coil_of_rope", "Coil of rope", "tool", 2.0, 20, effect=out["rope"]["effect"])
    thing("unopened_letter", "A letter you never opened", "keepsake", 0.02, 0, quest=True,
          effect="It names someone you have never met. Open it and a short quest begins")
    thing("lucky_chit", "A lucky chit", "keepsake", 0.0, 1,
          effect="Once a day, a failed haggle or a fizzled spell gets one more try")
    thing("mothers_whetstone", "Your mother's whetstone", "keepsake", 0.3, 5,
          effect="Your blades dull half as fast, and sharpen in a moment")
    thing("forged_pass", "A forged pass", "keepsake", 0.02, 0, quest=True,
          effect="Gets you through one checkpoint once")
    thing("ration", "Travel ration", "food", 0.4, 4, stack=20, use={"heal": 15, "over_s": 60})
    thing("apple", "Apple", "food", 0.15, 1, stack=50, use={"heal": 4, "over_s": 20})
    thing("cheese_wedge", "Wedge of cheese", "food", 0.3, 3, stack=20,
          use={"heal": 8, "over_s": 40})
    thing("ale", "Bottle of ale", "food", 0.5, 3, stack=20, use={"stamina": 30})
    thing("candle", "Candle", "misc", 0.1, 1, stack=50)
    thing("iron_key", "Iron key", "key", 0.05, 0, quest=True)
    thing("halfbell_cell_key", "Halfbell cell key", "key", 0.12, 0, quest=True,
          effect="Heavy iron, worn bright: the lockup's cell at Halfbell")
    # What a homestead is built of (play/homes.md, engine_rpg::homes). Light enough to carry a
    # load at a time. STAND-IN weights and prices.
    thing("quarried_stone", "Quarried stone", "material", 1.0, 3, stack=99,
          effect="A dressed block for footings and a hearth")
    thing("nails", "Nails", "material", 0.02, 1, stack=200,
          effect="Hand-forged, a fistful at a time")
    thing("thatch_bundle", "Bundle of thatch", "material", 1.5, 2, stack=50,
          effect="Reed from the lake shore, tied for a roof")
    thing("iron_fittings", "Iron fittings", "material", 1.5, 15, stack=20,
          effect="A pair of hinges, a latch and a lock plate")
    thing("paddock_deed", "Deed to the old paddock", "document", 0.05, 0, quest=True,
          effect="Ostrow's mark on it: the old paddock behind the farm is yours to build on")
    thing("paddock_key", "Key to the paddock house", "key", 0.05, 0, quest=True,
          effect="Opens the lock on your own door")
    # The Valley opening's things (wiki quests/main/a-rat-in-the-cellar.md; stand-ins until the
    # story is written).
    thing("bandage", "Bandage", "misc", 0.05, 2, stack=20,
          use={"heal": 6, "over_s": 10, "stops_bleeding": True}, effect="Stops a wound bleeding")
    thing("kits_case", "Kit's case", "document", 1.5, 0, quest=True,
          effect="Black leather, locked, with a Chartered Road tag")
    clothes("outrider_coat", "Outrider's coat", "gambeson", [0.24, 0.17, 0.1], "hose",
            [0.05, 0.04, 0.03], v=60, accent=[0.42, 0.08, 0.05], accent_on="collar",
            effect="A Chartered Road outrider's: a seat on any of its caravans")
    # Disguises (play/stealth.md, items/armour.md): clothes that pass you off as someone, by
    # what they pass for (NPC AI's words) and how well on their own (disguise.rs adds the
    # wearer's skill). STAND-IN looks in the colours those people wear in the Valley.
    clothes("watch_coat", "Watch coat", "gambeson", [0.3, 0.26, 0.18], "trousers",
            [0.1, 0.09, 0.08], v=45, accent=[0.2, 0.36, 0.2], accent_on="tabard",
            disguise={"what": "watch", "base": 0.5},
            effect="The village watch's quilted coat and green tabard: at a distance you are "
                   "one of them")
    clothes("guards_tabard", "Caravan guard's tabard", "gambeson", [0.22, 0.2, 0.16], "hose",
            [0.1, 0.08, 0.06], v=50, accent=[0.55, 0.42, 0.2], accent_on="tabard",
            disguise={"what": "guard", "base": 0.45},
            effect="Ochre over a quilted coat, as the guards who ride with the caravans wear")
    clothes("wardens_surcoat", "Seal Warden's surcoat", "gambeson", [0.07, 0.09, 0.16],
            "hose", [0.04, 0.04, 0.05], v=140, accent=[0.62, 0.5, 0.22], accent_on="tabard",
            disguise={"what": "seal", "base": 0.4},
            effect="Night blue and brass: doors open for it, and Wardens look hard at the "
                   "face above it")
    clothes("priests_habit", "Priest's habit", "gambeson", [0.33, 0.3, 0.25], "hose",
            [0.2, 0.18, 0.15], v=30, accent=[0.12, 0.1, 0.08], accent_on="collar",
            disguise={"what": "priest", "base": 0.55},
            effect="Undyed wool and a dark collar: nobody asks a priest where he is going")
    # A hood passes you off as nobody in particular, only not you.
    add({**out["plain_hood"], "disguise": {"what": "hood", "base": 0.25}})
    like("gaff_spear", id="boathook", name="Boathook", damage=17, value_chits=20, rarity="Common",
         weight_kg=2.4, reach_m=2.3, where="Old Sorrel, at the Burnt Mill",
         effect="A boatman's pole with an iron hook: pulls a guard down, or a foe off a ledge")
    like("club", id="shepherds_crook", name="Shepherd's crook", damage=7, reach_m=1.6,
         damage_kinds=["Blunt"], value_chits=8, effect="Catches a ewe by the leg")
    thing("wardens_letter", "Warden's letter", "document", 0.05, 0, quest=True,
          effect="Grey paper, a brass seal: orders about a courier and a case")
    thing("boat_letter", "Letter from the boat", "document", 0.05, 0, quest=True,
          effect="Water-stained, found aboard the boat on the lake")
    thing("lantern", "Lantern", "misc", 1.0, 6, effect="Lights the way, held or hung")
    # Enchanting's things (magic/enchanting.md, engine_rpg::enchanting). STAND-IN prices.
    thing("blank_scroll", "Blank scroll", "misc", 0.05, 6, stack=20,
          effect="Pale vellum sized for one binding: a spell written into it is read once")
    thing("glow_cloth", "Glow-cloth", "material", 0.2, 40, stack=10,
          effect="Cloth woven with glow: wrapped round enchanted work in the sun, it fills "
                 "its charge again, slowly")
    thing("cheese_wedge", "Wedge of cheese", "food", 0.4, 4, stack=10, use={"stamina": 15},
          effect="Gnawed at one end")
    crafting_items(add, out, like, thing)
    for book in books():
        add(book)
    for item in out.values():
        for k in [k for k, v in item.items() if v is None]:
            del item[k]
    return sorted(out.values(), key=lambda i: (i["category"], i["id"]))


# ---------------------------------------------------------------- crafting

# The plain brew of one effect: "<word> brew" (crafting/alchemy.md "How brewing works").
BREW_WORD = {
    "Heal": "Healing", "Mend": "Mending", "Stamina": "Stamina", "Clarity": "Clarity",
    "Warmth": "Warming", "Cool": "Cooling", "Breath": "Breathing", "Night eyes": "Night-eye",
    "Glow": "Glowing", "Cleanse": "Cleansing", "Strength": "Strength", "Quicken": "Quickening",
    "Numb": "Numbing", "Steady": "Steadying", "Rage": "Rage", "Visions": "Vision",
    "Sleep": "Sleeping", "Still heart": "Still-heart", "Sour": "Sour", "Choke": "Choking",
    "Weaken": "Weakening", "Paralyse": "Paralysing", "Harm": "Harming", "Bane": "Bane",
}
# What a plain brew does when drunk, where the rules can do it now.
BREW_USE = {
    "Heal": {"heal": 30, "over_s": 10}, "Mend": {"heal": 10, "stops_bleeding": True},
    "Stamina": {"stamina": 50}, "Clarity": {"mana": 40},
}
# Ingredients named like another item.
INGREDIENT_ID = {"Blackroot": "raw_blackroot"}
INGREDIENT_NAME = {"raw_blackroot": "Raw blackroot"}


def effects_table():
    return [(c[0], c[1], c[2]) for c in rows("crafting/alchemy.md", "Effect | In a potion")]


def ingredient_rows():
    """(name, where, effects, note, value) of every alchemy ingredient (crafting/alchemy.md)."""
    known = {e for e, _, _ in effects_table()}
    out = []
    for cells in all_tables("crafting/alchemy.md", "Ingredient | "):
        name = cells[0].split(",")[0].strip()
        first, _, rest = cells[2].partition(". ")
        fx = [f.strip().rstrip(".") for f in first.split(",")]
        if not all(f in known for f in fx):
            continue  # Changed parts: a different effect every time
        out.append((name, cells[1], fx, rest.strip().rstrip(".") or None, chits(cells[3])))
    return out


def restores(text):
    use = {}
    for what, key in (("health", "heal"), ("stamina", "stamina"), ("mana", "mana")):
        m = re.search(r"(\d+)\s+" + what, text)
        if m:
            use[key] = int(m.group(1))
    if "heal" in use:
        use["over_s"] = 60
    return use or None


# Dishes: value in chits (cooking.md leaves prices open).
DISH_VALUE = {
    "roast_meat": 5, "grilled_fish": 4, "bread": 2, "porridge": 2, "hunters_stew": 10,
    "fish_soup": 8, "mushroom_pie": 9, "crab_boil": 9, "goat_and_barley": 9, "trail_bread": 6,
    "jerky": 5, "smoked_eel": 8, "potted_boar": 10, "march_rations": 14,
}


def crafting_items(add, out, like, thing):
    """Ingredients with their effects, plain brews, cooking's ingredients and dishes, ore,
    hides and the smith's and leatherworker's parts (wiki crafting/*.md)."""
    for name, where, fx, note, value in ingredient_rows():
        iid = INGREDIENT_ID.get(name, slug(name))
        if iid in out:  # glow, lamplight moss, marrowfruit, marsh viper venom
            out[iid]["effects"] = fx
            continue
        add({"id": iid, "name": INGREDIENT_NAME.get(iid, name), "category": "ingredient",
             "type": "Alchemy ingredient", "effects": fx, "where": where, "effect": note,
             "weight_kg": 0.1, "value_chits": value or 0, "for_sale": value is not None,
             "rarity": "Fine" if (value or 0) >= 10 else "Common", "stack": 99})
    for effect, potion, poison in effects_table():
        add({"id": "brew_" + slug(effect), "name": f"{BREW_WORD[effect]} brew",
             "category": "potion" if potion else "poison", "type": "Brew", "effects": [effect],
             "effect": potion or poison, "use": BREW_USE.get(effect), "weight_kg": 0.3,
             "value_chits": 6 if potion else 8, "rarity": "Common", "stack": 20,
             "note": "a plain brew of one effect; value filled in by from_wiki.py"})

    # Cooking's ingredients (cooking.md "Ingredients"; the Valley's sheep and turnips too).
    def raw(iid, name, v, tags, w=0.3, heal=0, cat="ingredient", where=None):
        add({"id": iid, "name": name, "category": cat,
             "type": "Food" if cat == "food" else "Cooking ingredient", "tags": tags,
             "weight_kg": w, "value_chits": v, "rarity": "Common", "stack": 50,
             "use": {"heal": heal, "over_s": 20} if heal else None, "where": where})

    for iid, name, v, tags in (("wheat", "Wheat", 1, ["grain"]), ("barley", "Barley", 1, ["grain"]),
                               ("oats", "Oats", 1, ["grain"]), ("flour", "Flour", 2, ["flour"]),
                               ("fungal_flour", "Fungal flour", 1, ["flour"]),
                               ("rice", "Rice", 1, ["grain"]), ("lentils", "Lentils", 2, ["pulse"]),
                               ("butter", "Butter", 2, ["fat"]), ("honey", "Honey", 2, ["sweet"]),
                               ("olives", "Olives", 2, ["fruit"])):
        raw(iid, name, v, tags, w=0.5)
    for iid, name, v, tags, heal in (
            ("venison", "Venison", 2, ["meat"], 3), ("rabbit_meat", "Rabbit", 2, ["meat"], 3),
            ("boar_meat", "Boar", 3, ["meat"], 3), ("goat_meat", "Goat", 3, ["meat"], 3),
            ("mutton", "Mutton", 2, ["meat"], 3), ("river_fish", "River fish", 2, ["fish"], 3),
            ("smoked_fish", "Smoked fish", 3, ["fish"], 8), ("eel", "Eel", 3, ["fish"], 3),
            ("crab", "Crab", 4, ["shellfish"], 3), ("mussels", "Mussels", 1, ["shellfish"], 2),
            ("turnip", "Turnip", 1, ["root"], 2), ("onion", "Onion", 1, ["root"], 1),
            ("mineral_root", "Mineral-root", 1, ["root"], 2),
            ("lotus_root", "Lotus root", 1, ["root"], 2), ("mushrooms", "Mushrooms", 1, ["mushroom"], 2),
            ("citrus", "Citrus", 2, ["fruit"], 3), ("dates", "Dates", 2, ["fruit"], 3),
            ("grapes", "Grapes", 2, ["fruit"], 3)):
        raw(iid, name, v, tags, heal=heal, cat="food")
    out["apple"]["tags"] = ["fruit"]
    for iid, tags in (("thyme", ["herb"]), ("sea_salt", ["salt"]), ("bear_fat", ["fat"]),
                      ("glowcap", ["mushroom"])):
        out[iid]["tags"] = tags
    thing("wine", "Wine", "food", 0.8, 4, stack=20, use={"heal": 15, "over_s": 30},
          effect="Tipsy; a base for potions that hides the taste in someone's cup")
    thing("spirit", "Spirit", "food", 0.5, 5, stack=20, use={"stamina": 10},
          effect="Tipsy; a base for potions")
    thing("lamp_oil", "Lamp oil", "material", 0.5, 2, stack=20,
          effect="Burns in a lantern; a base for blade coatings")

    # Dishes (cooking.md "Everyday", "Rations and preserves").
    for cells in rows("crafting/cooking.md", "Dish | Ingredients | Station | Restores | Well fed"):
        iid = slug(cells[0])
        add({"id": iid, "name": cells[0], "category": "food", "type": "Meal",
             "use": restores(cells[3]), "effect": ("Well fed: " + cells[4]) if cells[4] else None,
             "weight_kg": 0.5, "value_chits": DISH_VALUE.get(iid, 4), "rarity": "Common",
             "stack": 10})
    for cells in rows("crafting/cooking.md", "Food | Ingredients | Rank | Keeps | Restores"):
        iid = slug(cells[0])
        if iid not in DISH_VALUE:
            continue
        add({"id": iid, "name": cells[0], "category": "food", "type": "Ration",
             "use": restores(cells[4]), "effect": f"Keeps {cells[3].lower()}",
             "weight_kg": 0.3, "value_chits": DISH_VALUE[iid], "rarity": "Common", "stack": 20})

    # Ore and the smith's parts (smithing.md "Ore and where to find it", "What you can make").
    for iid, name, w, v, tags, where in (
            ("iron_ore", "Iron ore", 1.5, 2, ["ore"], "Greystair's old pits; the Long Ridges"),
            ("bog_iron", "Bog iron", 1.5, 1, ["ore"], "The Middle River's marshes: a third slag"),
            ("silver_ore", "Silver ore", 1.5, 8, ["ore"], "Esk Stair"),
            ("charcoal", "Charcoal", 1.0, 1, ["fuel"], "Charcoal burners, a chit a sack"),
            ("leather_strip", "Leather strip", 0.1, 2, ["leather"], None),
            ("padding", "Padding", 0.5, 3, ["cloth"], None),
            ("cloth", "Linen cloth", 0.3, 3, ["cloth"], None),
            ("brass", "Brass", 0.5, 6, ["metal"], None),
            ("heavy_leather", "Heavy leather", 1.2, 10, ["leather"], None),
            ("fur", "Fur", 0.8, 8, ["fur"], None),
            ("deer_hide", "Deer hide", 2.0, 4, ["hide"], "Red deer"),
            ("wolf_pelt", "Wolf pelt", 1.5, 6, ["hide"], "Wolves"),
            ("rabbit_pelt", "Rabbit pelt", 0.2, 1, ["hide"], "Rabbits"),
            ("boar_hide", "Boar hide", 2.5, 5, ["hide"], "Wild boar"),
            ("bear_pelt", "Bear pelt", 5.0, 15, ["hide"], "Brown bears")):
        add({"id": iid, "name": name, "category": "material", "type": "Material", "tags": tags,
             "weight_kg": w, "value_chits": v, "rarity": "Common", "stack": 99, "where": where})
    # Light armour made at the workbench (smithing.md "Leatherwork").
    like("jerkin", id="padded_jack", name="Padded jack", value_chits=12, weight_kg=2.4,
         armour={"weight": "Light", "rating": 4, "poise": 1.2})
    like("jerkin", id="hunters_coat", name="Hunter's coat", value_chits=40, weight_kg=3.2,
         armour={"weight": "Light", "rating": 6, "poise": 1.8},
         effect="Fur-lined: keeps out the cold like a Warmth potion")
    like("jerkin", id="boiled_leather_cuirass", name="Boiled-leather cuirass", value_chits=45,
         weight_kg=4.0, armour={"weight": "Light", "rating": 8, "poise": 2.4})
    # What alchemy's bench recipes make that isn't an item yet.
    thing("glow_jar", "Glow jar", "misc", 0.4, 8, stack=10,
          effect="A lamp that needs no fire, for a week")
    thing("black_powder", "Black powder", "material", 0.5, 10, stack=20,
          effect="Firearms, mining and the occasional wall. Licence in most cities")
    thing("embalming_salt", "Embalming salt", "material", 0.3, 5, stack=20,
          effect="Keeps a body or a ham for a season")


def ingredient_id(name):
    n = name.strip().lower().removeprefix("ground ")
    return {"blackroot": "raw_blackroot"}.get(n, slug(n))


def recipe_inputs(text):
    """'Woundwort, healing moss, marrowfruit or leech spit' -> inputs with alternatives."""
    out = []
    for part in re.split(r",\s*", text):
        alts = [ingredient_id(p) for p in part.split(" or ")]
        rec = {"item": alts[0], "count": 1}
        if alts[1:]:
            rec["or"] = alts[1:]
        out.append(rec)
    return out


def rank_perk(text):
    parts = [p.strip() for p in text.split(",")]
    return parts[0], (slug(parts[1]) if len(parts) > 1 else None)


def forge_hours(text):
    t = text.lower()
    if t.startswith("half"):
        return 0.5
    m = re.match(r"([\d.]+)", t)
    return float(m.group(1)) if m else 1.0


def smith_parts(text):
    """'Leather strip, brass for the guard' -> inputs; None when a part isn't an item."""
    names = {"leather strip": "leather_strip", "leather strips": "leather_strip",
             "leather straps": "leather_strip", "timber": "timber", "leather": "leather",
             "padding": "padding", "cloth": "cloth", "brass": "brass", "fur": "fur",
             "heavy leather": "heavy_leather", "blackwater lacquer": "blackwater_lacquer"}
    out = []
    for p in re.split(r",\s*", text.strip()):
        if not p:
            continue
        m = re.match(r"(\d+)\s+(.*)", p)
        n, what = (int(m.group(1)), m.group(2)) if m else (1, p)
        what = re.sub(r" for the .*", "", what.lower().removeprefix("a ").strip())
        if what not in names:
            return None
        out.append({"item": names[what], "count": 2 if what == "leather straps" else n})
    return out


# Smithing rows that name an item by another name, or two items.
SMITH_IDS = {
    "Dagger": ["dirk"], "Sabre or cutlass": ["sabre", "cutlass"],
    "Great axe or war hammer": ["great_axe", "war_hammer"], "Iron helm": ["helm"],
    "Mail hood, mail chausses": ["mail_coif", "mail_chausses"], "Plate cuirass": ["cuirass"],
    "Plate arms, plate legs": ["plate_arms", "plate_legs"], "Leather jerkin": ["jerkin"],
}

# Cooking: what each dish takes (cooking.md's words made into inputs) and where.
COOK = {
    "roast_meat": ([{"item": "#meat"}], "fire", "Novice", 0.5),
    "grilled_fish": ([{"item": "#fish"}], "fire", "Novice", 0.5),
    "bread": ([{"item": "#flour"}], "kitchen", "Novice", 1.0),
    "porridge": ([{"item": "barley", "or": ["oats"]}], "fire", "Novice", 0.5),
    "hunters_stew": ([{"item": "venison", "or": ["boar_meat"]}, {"item": "#root"},
                      {"item": "thyme"}], "fire", "Novice", 1.0),
    "fish_soup": ([{"item": "#fish"}, {"item": "#root"}, {"item": "#salt"}], "fire", "Novice", 1.0),
    "mushroom_pie": ([{"item": "#mushroom"}, {"item": "fungal_flour"}, {"item": "butter"}],
                     "kitchen", "Novice", 1.0),
    "crab_boil": ([{"item": "crab"}, {"item": "#salt"}, {"item": "citrus"}], "fire", "Novice", 0.5),
    "goat_and_barley": ([{"item": "goat_meat"}, {"item": "barley"}, {"item": "thyme"}], "fire",
                        "Novice", 1.0),
    "trail_bread": ([{"item": "#flour"}, {"item": "#salt"}, {"item": "#fruit"}], "kitchen",
                    "Apprentice", 1.0),
    "jerky": ([{"item": "#meat"}, {"item": "#salt"}], "fire", "Apprentice", 2.0),
    "smoked_eel": ([{"item": "eel"}], "fire", "Expert", 4.0),
    "potted_boar": ([{"item": "boar_meat"}, {"item": "#fat"}, {"item": "#salt"}], "kitchen",
                    "Expert", 2.0),
    "march_rations": ([{"item": "barley"}, {"item": "jerky"}, {"item": "#fat"}, {"item": "#salt"}],
                      "kitchen", "Expert", 2.0),
}

# Alchemy's bench recipes (followed exactly): the wiki's recipe words as inputs.
BENCH = {
    "lock_acid": ["brimstone", "sea_salt"], "ward_chalk": ["salt_crab_shell", "silver_filings"],
    "glow_jar": ["glowcap", "glow_glands", "eel_oil"],
    "blackwater_lacquer": ["saltreed", "eel_oil"],
    "black_powder": ["guano", "brimstone", "charcoal"],
    "embalming_salt": ["sea_salt", "saltreed", "thyme"],
}

POTION_BASE = {"water": "water", "water or spirit": "water", "spirit": "spirit", "wine": "wine",
               "bear fat": "fat", "cloudwater": "cloudwater", "smoke jar": "smoke_jar",
               "dust": "dust", "oil": "oil"}


def recipes(items):
    """Every recipe in crafting/*.md that makes an item there is (records kind `recipe`)."""
    out = {}

    def recipe(rid, **kw):
        rec = {"id": rid, **{k: v for k, v in kw.items() if v is not None}}
        for i in rec["inputs"]:
            i.setdefault("count", 1)
            for o in [i["item"], *i.get("or", [])]:
                assert o.startswith("#") or o in items, (rid, o)
        assert rec["output"] in items, (rid, rec["output"])
        assert rid not in out, rid
        out[rid] = rec

    def shared(ins):
        counts = {}
        for i in ins:
            for e in items[i["item"]].get("effects", []):
                counts[e] = counts.get(e, 0) + 1
        return [e for e, n in counts.items() if n >= 2]

    skipped = []
    # Alchemy's potions, tonics, thieves' brews, poisons and dark brews.
    for header, (n, i, b, r, note) in (
            ("Potion | Ingredients | Base | Rank | Strength", (0, 1, 2, 3, 4)),
            ("Potion | Ingredients | Rank | Strength | The catch", (0, 1, None, 2, 3)),
            ("Potion | Ingredients | Base | Rank | What it does", (0, 1, 2, 3, 4)),
            ("Poison | Ingredients | Base | Rank | What it does", (0, 1, 2, 3, 4)),
            ("Brew | Ingredients | Rank | What it does", (0, 1, None, 2, 3))):
        for cells in rows("crafting/alchemy.md", header):
            rid = slug(cells[n])
            output = {"nightcap_strong": "nightcap"}.get(rid, rid)
            ins = recipe_inputs(cells[i])
            if output not in items or any(x["item"] not in items for x in ins):
                skipped.append(cells[n])
                continue
            rank, perk = rank_perk(cells[r])
            fx = shared(ins)
            recipe(rid, name=cells[n], craft="alchemy", station="bench", inputs=ins,
                   output=output, rank=rank, perk=perk, hours=0.5,
                   base=POTION_BASE[cells[b].lower()] if b is not None else "water",
                   effects=fx, exact=not fx or None, note=cells[note])
    for cells in rows("crafting/alchemy.md", "Product | Recipe | Rank | Used for"):
        rid = slug(cells[0])
        recipe(rid, name=cells[0], craft="alchemy", station="bench",
               inputs=[{"item": x} for x in BENCH[rid]], output=rid, rank=cells[2], hours=1.0,
               exact=True, note=cells[3])
    # Smelting and smithing (smithing.md).
    for out_id, ins, rank in (("iron_ingot", [{"item": "iron_ore", "count": 2}], "Novice"),
                              ("steel_ingot", [{"item": "iron_ingot"}, {"item": "charcoal"}],
                               "Novice"),
                              ("silver", [{"item": "silver_ore", "count": 2}], "Expert")):
        recipe("smelt_" + out_id, name=items[out_id]["name"], craft="smithing", station="smelter",
               inputs=ins, output=out_id, rank=rank, hours=0.5)
    recipe("smelt_bog_iron", name="Iron ingot (bog iron)", craft="smithing", station="smelter",
           inputs=[{"item": "bog_iron", "count": 3}], output="iron_ingot", rank="Novice",
           hours=0.5)
    for cells in all_tables("crafting/smithing.md", "Item | Ingots | Other parts | Rank"):
        m = re.match(r"(\d+)\s*(iron|silver|stormglass)?", cells[1])
        metal = {"iron": "iron_ingot", None: "steel_ingot"}.get(m.group(2)) if m else None
        other = smith_parts(cells[2]) if cells[2] else []
        ids = SMITH_IDS.get(cells[0], [slug(cells[0])])
        if metal is None or other is None or any(x not in items for x in ids):
            skipped.append(cells[0])
            continue
        rank, perk = rank_perk(cells[3])
        for iid in ids:
            recipe(iid, name=items[iid]["name"], craft="smithing", station="anvil",
                   inputs=[{"item": metal, "count": int(m.group(1))}] + other, output=iid,
                   rank=rank, perk=perk, hours=forge_hours(cells[4]))
    # Leatherwork: tanning on the rack, cutting and sewing at the workbench.
    for hide, makes, n in (("deer_hide", "leather", 1), ("wolf_pelt", "leather", 1),
                           ("boar_hide", "heavy_leather", 1), ("bear_pelt", "heavy_leather", 2)):
        recipe("tan_" + hide, name=f"{items[makes]['name']} ({items[hide]['name'].lower()})",
               craft="leatherwork", station="rack", inputs=[{"item": hide}], output=makes,
               count=n, rank="Novice", hours=6.0)
    recipe("tan_rabbit_pelt", name="Leather (rabbit pelts)", craft="leatherwork", station="rack",
           inputs=[{"item": "rabbit_pelt", "count": 3}], output="leather", rank="Novice",
           hours=6.0)
    recipe("fur_wolf_pelt", name="Fur (wolf pelt)", craft="leatherwork", station="rack",
           inputs=[{"item": "wolf_pelt"}], output="fur", rank="Novice", hours=6.0)
    recipe("leather_strips", name="Leather strips", craft="leatherwork", station="workbench",
           inputs=[{"item": "leather"}], output="leather_strip", count=4, rank="Novice",
           hours=0.25)
    recipe("padding", name="Padding", craft="leatherwork", station="workbench",
           inputs=[{"item": "cloth", "count": 2}], output="padding", rank="Novice", hours=0.5)
    for cells in rows("crafting/smithing.md", "Light armour | Materials | Rank | Armour"):
        ids = SMITH_IDS.get(cells[0], [slug(cells[0])])
        ins = smith_parts(cells[1])
        if ins is None or any(x not in items for x in ids):
            skipped.append(cells[0])
            continue
        for iid in ids:
            recipe(iid, name=items[iid]["name"], craft="leatherwork", station="workbench",
                   inputs=ins, output=iid, rank=cells[2], hours=2.0, note=f"Armour {cells[3]}")
    # Cooking.
    recipe("flour", name="Flour", craft="cooking", station="kitchen",
           inputs=[{"item": "wheat", "count": 2}], output="flour", rank="Novice", hours=0.5)
    for iid, (ins, station, rank, hours) in COOK.items():
        recipe(iid, name=items[iid]["name"], craft="cooking", station=station,
               inputs=[dict(x) for x in ins], output=iid, rank=rank, hours=hours,
               note=items[iid].get("effect"))
    if skipped:
        print("recipes skipped (no item for them yet): " + ", ".join(skipped))
    return sorted(out.values(), key=lambda r: (r["craft"], r["id"]))


# ---------------------------------------------------------------- books

def infobox(path):
    """The title and the ```infobox fields of a wiki page."""
    text = path.read_text()
    title = re.search(r"^# (.+)$", text, re.M).group(1).strip()
    box = re.search(r"```infobox\n(.*?)```", text, re.S)
    fields = {}
    for line in (box.group(1) if box else "").splitlines():
        if ":" in line:
            k, v = line.split(":", 1)
            fields[k.strip().lower()] = strip_md(v.strip())
    return title, fields


def books():
    """Every book in wiki lore/books as a document item: its price, and the skill it teaches
    the first time it is read ("Alchemy +2"; a lesson that isn't a skill stays in the effect)."""
    skill_ids = {slug(s["name"]): s["id"] for s in skills()}
    out = []
    for path in sorted((WIKI / "lore" / "books").glob("*.md")):
        if path.stem == "index":
            continue
        title, f = infobox(path)
        price = re.search(r"([\d.]+)\s*(chit|mark|ascent)", f.get("value", ""))
        value = chits(price.group(0)) if price else None
        book = {
            "id": slug(path.stem), "name": title, "category": "document", "type": "Book",
            "weight_kg": 0.6, "value_chits": value or 0, "rarity": "Common", "stack": 10,
            "for_sale": value is not None, "effect": f.get("summary"),
            "where": f.get("where"),
        }
        m = re.match(r"([A-Za-z ]+?)(?: \([^)]*\))? \+(\d+)", f.get("teaches", ""))
        if m and slug(m.group(1)) in skill_ids:
            book["teaches"] = {"skill": skill_ids[slug(m.group(1))], "levels": int(m.group(2))}
        out.append(book)
    return out


# ---------------------------------------------------------------- origins

KIT = {
    "Work clothes": ("work_clothes", 1), "a pitchfork": ("pitchfork", 1),
    "A coil of rope": ("coil_of_rope", 1), "a gutting knife": ("gutting_knife", 1),
    "A porter's harness": ("porters_harness", 1),
    "a cracked Clay Seal nobody will honour": ("cracked_clay_seal", 1),
    "Hand wraps": ("hand_wraps", 1), "a broom": ("broom", 1),
    "A pilgrim's staff": ("pilgrims_staff", 1), "festival bread": ("festival_bread", 2),
    "A training bow and 10 arrows": ("training_bow", 1),
    "discharge papers": ("discharge_papers", 1), "A gleaner's sack": ("gleaners_sack", 1),
    "a moss knife": ("moss_knife", 1), "two lamplight caps": ("lamplight_cap", 2),
    "A groom's coat": ("grooms_coat", 1), "a feed hook": ("feed_hook", 1),
    "a Brinewing feather": ("brinewing_feather", 1), "A hauler's maul": ("haulers_maul", 1),
    "a hushstone chip": ("hushstone_chip", 1), "A tiler's kit": ("tilers_kit", 1),
    "a cracked pattern tile": ("cracked_pattern_tile", 1), "A sand veil": ("sand_veil", 1),
    "a sieve": ("sieve", 1), "a pinch of nest-metal": ("nest_metal", 1),
    "A lamplighter's pole": ("lamplighters_pole", 1), "a dark lantern": ("dark_lantern", 1),
    "One good coat": ("good_coat", 1), "a servant's livery": ("servants_livery", 1),
}
# Everyone wears something: origins whose kit has no clothes start in plain work clothes.
DRESSED = {"work_clothes", "grooms_coat", "good_coat", "servants_livery", "sand_veil"}
EXTRA = {"washed_out_recruit": [("arrow", 10)]}
# Each origin's own opening quest (assets/rpg/scripts/quests); the rest wait for the story.
OPENING = {"valley_hand": "valley_dawn"}
# Where and when each origin's game begins (a story place, an hour); the rest begin in the yard.
START = {"valley_hand": {"start_at": "sheepfold", "start_hour": 5.6}}


def origins(item_ids):
    text = (WIKI / "play/character-creation.md").read_text()
    stories = dict(re.findall(r"- \*\*([^*]+)\*\*: (.+?)(?=\n- \*\*|\n\n)", text, re.S))
    out = []
    for cells in rows("play/character-creation.md", "Origin | Where"):
        name = cells[0]
        oid = slug(name)
        kit, marks = [], 0
        for part in [p.strip() for p in cells[4].split(",")]:
            m = re.match(r"(\d+) marks", part)
            if m:
                marks = int(m.group(1))
                continue
            iid, count = KIT[part]
            kit.append({"item": iid, "count": count})
        kit += [{"item": i, "count": c} for i, c in EXTRA.get(oid, [])]
        if not any(k["item"] in DRESSED for k in kit):
            kit.insert(0, {"item": "work_clothes", "count": 1})
        for k in kit:
            assert k["item"] in item_ids, k
        out.append({
            "id": oid, "name": name, "home": cells[1],
            "attributes": [a.strip().lower() for a in cells[2].split(",")],
            "skills": [slug(s.strip()) for s in cells[3].split(",")],
            "kit": kit, "marks": marks,
            "story": " ".join(stories.get(name, "").split()),
            **({"quest": OPENING[oid]} if oid in OPENING else {}),
            **START.get(oid, {}),
        })
    assert len(out) == 13
    return out


def keepsakes():
    ids = {"A letter you never opened": "unopened_letter", "A lucky chit": "lucky_chit",
           "Your mother's whetstone": "mothers_whetstone",
           "A Brinewing feather": "brinewing_feather", "A forged pass": "forged_pass",
           "Nothing": None}
    out = []
    for cells in rows("play/character-creation.md", "Keepsake | What it does"):
        name = cells[0]
        rec = {"id": slug(name.replace("A ", "", 1).replace("Your ", "", 1)), "name": name,
               "text": cells[1], "item": ids[name]}
        if name == "Nothing":
            rec["marks"] = 10
        out.append(rec)
    return [{k: v for k, v in r.items() if v is not None} for r in out]


# ---------------------------------------------------------------- loot

def loot():
    """Leveled lists, as the Creation Kit's: entries (level, item or list, count [min, max]);
    a list picks one entry at or below the player's level (the highest such level only, unless
    `from_all_levels`), or every one if `use_all`; `chance_none` for the whole list, and our
    own `chance` per entry."""
    return [
        {"id": "coins_poor", "entries": [
            {"level": 1, "item": "chit", "count": [3, 12]},
            {"level": 8, "item": "chit", "count": [10, 30]},
            {"level": 20, "item": "chit", "count": [25, 80]}]},
        {"id": "weapon_common", "from_all_levels": True, "entries": [
            {"level": 1, "item": "club"}, {"level": 1, "item": "hatchet"},
            {"level": 1, "item": "kitchen_knife"}, {"level": 3, "item": "dirk"},
            {"level": 4, "item": "short_spear"}, {"level": 5, "item": "arming_sword"},
            {"level": 6, "item": "cutlass"}, {"level": 8, "item": "bearded_axe"},
            {"level": 10, "item": "flanged_mace"}, {"level": 12, "item": "sabre"},
            {"level": 15, "item": "longsword"}, {"level": 20, "item": "greatsword"},
            {"level": 20, "item": "war_hammer"}, {"level": 24, "item": "great_axe"}]},
        {"id": "armour_light", "from_all_levels": True, "entries": [
            {"level": 1, "item": "leather_cap"}, {"level": 1, "item": "jerkin"},
            {"level": 1, "item": "boots"}, {"level": 2, "item": "gloves"},
            {"level": 2, "item": "bracers"}, {"level": 3, "item": "leather_leggings"},
            {"level": 6, "item": "lacquered_jack"}, {"level": 10, "item": "mail_shirt"},
            {"level": 12, "item": "mail_coif"}, {"level": 14, "item": "brigandine"}]},
        {"id": "potions_common", "chance_none": 0.3, "from_all_levels": True, "entries": [
            {"level": 1, "item": "mending_draught"}, {"level": 1, "item": "warmth"},
            {"level": 4, "item": "second_wind"}, {"level": 6, "item": "healing_potion"},
            {"level": 8, "item": "clarity"}, {"level": 10, "item": "clean_blood_tonic"}]},
        {"id": "food_farm", "use_all": True, "entries": [
            {"level": 1, "item": "apple", "count": [1, 4], "chance": 0.6},
            {"level": 1, "item": "cheese_wedge", "count": [1, 2], "chance": 0.4},
            {"level": 1, "item": "ration", "count": [1, 2], "chance": 0.3},
            {"level": 1, "item": "ale", "count": [1, 3], "chance": 0.4},
            {"level": 1, "item": "festival_bread", "chance": 0.2}]},
        {"id": "tools_farm", "chance_none": 0.4, "from_all_levels": True, "entries": [
            {"level": 1, "item": "coil_of_rope"},
            {"level": 1, "item": "candle", "count": [2, 6]},
            {"level": 1, "item": "sieve"}, {"level": 1, "item": "pitchfork"},
            {"level": 3, "item": "lockpicks", "count": [1, 3]},
            {"level": 5, "item": "healers_satchel"}]},
        {"id": "valley_farm_chest", "use_all": True, "entries": [
            {"level": 1, "list": "coins_poor"}, {"level": 1, "list": "food_farm"},
            {"level": 1, "list": "tools_farm"}, {"level": 1, "list": "potions_common"}]},
        {"id": "bandit_body", "use_all": True, "entries": [
            {"level": 1, "list": "weapon_common"}, {"level": 1, "list": "armour_light"},
            {"level": 1, "list": "coins_poor"}, {"level": 1, "list": "potions_common"}]},
        {"id": "cellar_crate", "use_all": True, "entries": [
            {"level": 1, "list": "food_farm"}, {"level": 1, "item": "ale", "count": [0, 4]},
            {"level": 1, "list": "tools_farm"}]},
        # What the Valley's traders sell (engine_rpg Merchant.restock, people.json).
        {"id": "tavern_stock", "use_all": True, "entries": [
            {"level": 1, "item": "ale", "count": [4, 8]},
            {"level": 1, "item": "festival_bread", "count": [2, 4]},
            {"level": 1, "item": "cheese_wedge", "count": [2, 4]},
            {"level": 1, "item": "ration", "count": [3, 6]},
            {"level": 1, "item": "apple", "count": [3, 6]},
            {"level": 1, "item": "candle", "count": [2, 4]}]},
        {"id": "farm_stock", "use_all": True, "entries": [
            {"level": 1, "list": "tools_farm"}, {"level": 1, "list": "food_farm"},
            {"level": 1, "list": "builders_yard"}]},
        # What Ostrow keeps by for the paddock's builders (homes.rs).
        {"id": "builders_yard", "use_all": True, "entries": [
            {"level": 1, "item": "quarried_stone", "count": [16, 24]},
            {"level": 1, "item": "timber", "count": [24, 40]},
            {"level": 1, "item": "thatch_bundle", "count": [8, 12]}]},
        {"id": "arena_stock", "use_all": True, "entries": [
            {"level": 1, "item": "club"}, {"level": 1, "item": "short_spear"},
            {"level": 1, "item": "arming_sword", "chance": 0.5},
            {"level": 1, "item": "buckler"}, {"level": 1, "item": "round_shield", "chance": 0.6},
            {"level": 1, "item": "arrow", "count": [10, 30]}, {"level": 1, "list": "weapon_common"},
            {"level": 1, "list": "armour_light"}, {"level": 1, "item": "bandage", "count": [2, 4]}]},
        {"id": "caravan_stock", "use_all": True, "entries": [
            {"level": 1, "item": "ration", "count": [4, 8]},
            {"level": 1, "item": "bandage", "count": [2, 5]},
            {"level": 1, "item": "healing_potion", "count": [1, 3]},
            {"level": 1, "item": "coil_of_rope"},
            {"level": 1, "item": "bedroll_and_tent", "chance": 0.6},
            {"level": 1, "list": "weapon_common"}, {"level": 1, "list": "armour_light"},
            {"level": 1, "list": "tools_farm"},
            # Books for the road (wiki lore/books).
            {"level": 1, "item": "how_to_read_a_seal", "chance": 0.5},
            {"level": 1, "item": "the_charter_of_the_road", "chance": 0.4}]},
        # The West End's traders (village.rs, people.json).
        {"id": "smith_stock", "use_all": True, "entries": [
            {"level": 1, "item": "hatchet"}, {"level": 1, "item": "kitchen_knife", "count": [1, 2]},
            {"level": 1, "item": "pitchfork", "chance": 0.7},
            {"level": 1, "item": "iron_ingot", "count": [2, 5]},
            {"level": 1, "item": "steel_ingot", "count": [0, 2]},
            # What a smith works with (crafting/smithing.md).
            {"level": 1, "item": "iron_ore", "count": [2, 4]},
            {"level": 1, "item": "charcoal", "count": [2, 5]},
            {"level": 1, "item": "leather_strip", "count": [2, 6]},
            {"level": 1, "item": "leather", "count": [1, 3]},
            # A builder's ironmongery (homes.rs).
            {"level": 1, "item": "nails", "count": [40, 80]},
            {"level": 1, "item": "iron_fittings", "count": [2, 4]},
            {"level": 1, "list": "weapon_common"}, {"level": 1, "list": "weapon_common"},
            {"level": 1, "list": "armour_light"},
            {"level": 1, "item": "the_long_strike", "chance": 0.3}]},
        {"id": "baker_stock", "use_all": True, "entries": [
            {"level": 1, "item": "festival_bread", "count": [4, 8]},
            {"level": 1, "item": "bread", "count": [2, 5]},
            {"level": 1, "item": "flour", "count": [2, 5]},
            {"level": 1, "item": "ration", "count": [3, 6]},
            {"level": 1, "item": "apple", "count": [2, 5]},
            {"level": 1, "item": "cheese_wedge", "count": [1, 3]}]},
        {"id": "cloth_stock", "use_all": True, "entries": [
            {"level": 1, "item": "work_clothes", "count": [1, 3]},
            {"level": 1, "item": "plain_coat"}, {"level": 1, "item": "plain_hood", "count": [1, 2]},
            {"level": 1, "item": "plain_shoes", "count": [1, 2]},
            {"level": 1, "item": "good_coat", "chance": 0.4},
            {"level": 1, "item": "servants_livery", "chance": 0.3}]},
        {"id": "greengrocer_stock", "use_all": True, "entries": [
            {"level": 1, "item": "apple", "count": [4, 9]},
            {"level": 1, "item": "cheese_wedge", "count": [1, 3]},
            {"level": 1, "item": "herbs", "count": [1, 4]},
            {"level": 1, "item": "turnip", "count": [3, 6]},
            {"level": 1, "item": "onion", "count": [2, 5]},
            {"level": 1, "item": "barley", "count": [2, 4]},
            {"level": 1, "item": "thyme", "count": [1, 3]},
            {"level": 1, "item": "mutton", "count": [1, 2], "chance": 0.6},
            {"level": 1, "item": "ration", "count": [1, 3]},
            {"level": 1, "item": "lamplight_cap", "count": [1, 3], "chance": 0.4}]},
        {"id": "healer_stock", "use_all": True, "entries": [
            {"level": 1, "item": "bandage", "count": [3, 6]},
            {"level": 1, "item": "mending_draught", "count": [1, 3]},
            {"level": 1, "item": "healing_potion", "count": [0, 2]},
            {"level": 1, "item": "clean_blood_tonic", "chance": 0.5},
            {"level": 1, "item": "bone_knit_salve", "chance": 0.3},
            {"level": 1, "item": "herbs", "count": [2, 5]},
            # Ingredients the Valley doesn't grow (crafting/alchemy.md).
            {"level": 1, "item": "healing_moss", "count": [2, 5]},
            {"level": 1, "item": "snowbell", "count": [1, 3], "chance": 0.6},
            {"level": 1, "item": "pilgrims_balm", "count": [1, 2], "chance": 0.4},
            {"level": 1, "item": "mire_lily", "chance": 0.3},
            {"level": 1, "item": "field_alchemy_kit", "chance": 0.3},
            {"level": 1, "item": "a_hedge_herbal", "chance": 0.5}]},
        {"id": "coppersmith_stock", "use_all": True, "entries": [
            {"level": 1, "item": "lantern", "count": [1, 2]},
            {"level": 1, "item": "candle", "count": [3, 6]},
            {"level": 1, "item": "signal_lamp"},
            {"level": 1, "item": "sieve", "count": [1, 2]},
            {"level": 1, "item": "dark_lantern", "chance": 0.4},
            {"level": 1, "item": "key_blanks_and_files", "chance": 0.3}]},
    ]


# ---------------------------------------------------------------- factions and outlooks

# How each guild weighs what you do (an outlook id), by its wiki page; the wiki says what each
# guild wants, and the outlooks below put numbers on it.
GUILD_OUTLOOK = {
    "accord-of-four-keys": "pious",
    "brass-circuit": "fighters",
    "chartered-road": "merchants",
    "keepers-road": "keepers",
    "last-writ": "assassins",
    "makers-compact": "crafters",
    "pattern-office": "engineers",
    "root-ledger": "herbalists",
    "spillward": "mages",
    "thieves-guild": "thieves",
}

# Groups of the Valley opening's people (assets/records/rpg/people.json `faction` and
# `faction.*` groups) that are not guilds: not in the wiki's faction pages.
LOCAL_FACTIONS = [
    {"id": "villager", "name": "the villagers", "group": "folk", "outlook": "folk",
     "joinable": False, "note": "the people of a village or town; not in the wiki's faction pages"},
    {"id": "village_watch", "name": "the village watch", "group": "watch", "outlook": "watch",
     "joinable": False, "note": "a village's watchmen and the reeve; not in the wiki's faction pages"},
    {"id": "seal_wardens", "name": "the Seal Wardens", "group": "watch", "outlook": "watch",
     "joinable": False, "base": "The Gilded Ascent",
     "note": "the Chartered Road's wardens of the seals (factions/chartered-road.md)"},
    {"id": "bandit", "name": "the Burnt Mill gang", "group": "gang", "outlook": "bandits",
     "joinable": False, "note": "Old Sorrel's gang at the Burnt Mill; not in the wiki's faction pages"},
]


def factions():
    """The wiki's ten great guilds (wiki/src/factions/*.md) with their ranks, and the opening's
    local groups. A rank needs standing with the guild: 0 to join, then evenly to 90 for the
    top (the story can promote past it)."""
    out = []
    for path in sorted((WIKI / "factions").glob("*.md")):
        key = path.stem
        if key == "index":
            continue
        text = path.read_text()
        name = re.search(r"^# (.+)$", text, re.M).group(1).strip()
        info = {}
        for line in text.splitlines():
            m = re.match(r"^(Type|Base|Leader|Joinable): (.+)$", line)
            if m:
                info[m.group(1).lower()] = strip_md(m.group(2))
        summary = re.search(r"^summary: (.+)$", text, re.M)
        ranks, inside = [], False
        for line in text.splitlines():
            if line.startswith("## Ranks"):
                inside = True
                continue
            if inside and line.startswith("## "):
                break
            if inside and line.startswith("| ") and not line.startswith("| Rank"):
                cells = [strip_md(c) for c in line.strip().strip("|").split("|")]
                ranks.append({"name": cells[0], "text": cells[-1].rstrip(".") + "."})
        n = len(ranks)
        for i, r in enumerate(ranks):
            r["standing"] = round(90 * i / (n - 1)) if n > 1 else 0
        out.append({
            "id": slug(key.replace("-", " ")),
            "name": name,
            "group": "guild",
            "type": info.get("type", ""),
            "base": info.get("base", ""),
            "leader": info.get("leader", ""),
            "joinable": info.get("joinable", "").lower().startswith("yes"),
            "outlook": GUILD_OUTLOOK[key],
            "summary": strip_md(summary.group(1)) if summary else "",
            "wiki": f"factions/{path.name}",
            "ranks": ranks,
        })
    return out + LOCAL_FACTIONS


# How a group weighs a deed: a multiplier on the deed's own weight (crimes count against you,
# good deeds for you; a negative multiplier turns that round, as thieves admire a clean job).
# A deed not named counts as itself (1). The kinds and their weights are engine_rpg::reputation's
# (after Fallout: New Vegas's 1, 2, 4, 7, 12 steps): trespass 2, theft 4, assault 7, murder 12
# against; trade 1, gift 2, paid 2, help 4, heal 4, slay 4, defend 7, rescue 12 for.
OUTLOOKS = [
    {"id": "folk", "name": "ordinary people",
     "deeds": {"trade": 0.5, "paid": 0.5, "defend": 1.2, "slay": 0.8}},
    {"id": "watch", "name": "the law",
     "deeds": {"trespass": 1.5, "theft": 1.5, "assault": 1.5, "murder": 2.0, "jailbreak": 2.0,
               "help": 0.7, "paid": 1.5, "trade": 0.2, "defend": 1.2, "slay": 1.0}},
    {"id": "merchants", "name": "merchants",
     "deeds": {"theft": 2.0, "murder": 1.5, "trade": 1.5, "paid": 1.0}},
    {"id": "thieves", "name": "thieves",
     "deeds": {"theft": -0.5, "trespass": -0.3, "assault": 0.5, "paid": -0.5, "trade": 0.5}},
    {"id": "pious", "name": "the devout",
     "deeds": {"murder": 2.0, "assault": 1.5, "heal": 2.0, "help": 1.2, "rescue": 1.5,
               "gift": 1.2, "slay": 0.5}},
    {"id": "fighters", "name": "fighters",
     "deeds": {"assault": 0.3, "slay": 1.5, "defend": 1.5, "theft": 0.7, "trade": 0.3}},
    {"id": "keepers", "name": "animal keepers",
     "deeds": {"defend": 1.3, "heal": 1.3, "slay": 0.5}},
    {"id": "assassins", "name": "killers for hire",
     "deeds": {"murder": -0.2, "assault": 0.0, "theft": 0.3, "trespass": 0.0, "paid": 0.0}},
    {"id": "crafters", "name": "craftspeople",
     "deeds": {"trade": 1.3, "theft": 1.3, "gift": 1.2}},
    {"id": "engineers", "name": "engineers",
     "deeds": {"trade": 1.0, "help": 1.2}},
    {"id": "herbalists", "name": "herbalists",
     "deeds": {"heal": 1.5, "trade": 1.0}},
    {"id": "mages", "name": "mages",
     "deeds": {"help": 1.2, "rescue": 1.3}},
    {"id": "bandits", "name": "outlaws",
     "deeds": {"theft": -1.0, "trespass": 0.0, "assault": -0.3, "murder": 0.3, "slay": -1.0,
               "paid": -1.0, "help": 0.5, "defend": 0.0, "trade": 0.5}},
]


def outlooks():
    return OUTLOOKS


def main():
    data = {"skill": skills(), "item": items()}
    ids = {i["id"] for i in data["item"]}
    data["recipe"] = recipes({i["id"]: i for i in data["item"]})
    data["origin"] = origins(ids)
    data["keepsake"] = keepsakes()
    data["loot"] = loot()
    data["faction"] = factions()
    data["outlook"] = outlooks()
    outlook_ids = {o["id"] for o in data["outlook"]}
    for f in data["faction"]:
        assert f["outlook"] in outlook_ids, f
    for rec in data["keepsake"]:
        assert rec.get("item") is None or rec["item"] in ids, rec
    for lst in data["loot"]:
        for e in lst["entries"]:
            assert "list" in e or e["item"] in ids, e
    for n, rec in enumerate(data["skill"]):
        rec["order"] = n
    OUT.mkdir(parents=True, exist_ok=True)
    for kind, recs in data.items():
        for rec in recs:
            assert "kind" not in rec and "delete" not in rec, rec["id"]
        path = OUT / ("loot.json" if kind == "loot" else f"{kind}s.json")
        body = json.dumps({"kind": kind, "records": recs}, indent=1, ensure_ascii=False) + "\n"
        path.write_text(body)
        print(f"{path.relative_to(ROOT)}: {len(recs)} {kind} records")


if __name__ == "__main__":
    main()
