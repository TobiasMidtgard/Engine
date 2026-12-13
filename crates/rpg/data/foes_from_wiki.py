#!/usr/bin/env python3
"""Builds the RPG's foe and zone records from the player wiki's bestiary and world pages.

    python3 crates/rpg/data/foes_from_wiki.py      # from the repository root

* **Foes** (kind "foe"): every row of a creature page's Stats table (wiki/src/creatures/*.md:
  Kind, Level, Health, Poise, Damage, XP), every row of the human enemies' tables (Enemy, Level,
  Health, Poise, Damage, Armour, Tactics, XP) and every boss (wiki/src/creatures/bosses.md:
  Boss, Where, Level, Health). A range in the wiki ("3 to 12", "80 to 160") is kept as a range:
  a foe met at a level inside it gets the numbers at the same point of theirs. What the wiki
  leaves open (a boss's damage, poise and experience) is filled in here and said in `note`.
* **Zones** (kind "zone"): every region and dungeon page's `Levels: a to b` (wiki/src/world/
  regions, wiki/src/world/dungeons): what a place's foes are levelled to.

Writes assets/records/rpg/foes.json in the engine's records format.
"""

import json
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[3]
WIKI = ROOT / "wiki" / "src"
OUT = ROOT / "assets" / "records" / "rpg" / "foes.json"


def slug(name):
    s = name.lower().replace("'", "").replace("’", "")
    s = re.sub(r"\([^)]*\)", "", s)
    s = re.sub(r"[^a-z0-9]+", "_", s).strip("_")
    return re.sub(r"^the_", "", s)


def strip_md(text):
    text = re.sub(r"\[([^\]]+)\]\([^)]*\)", r"\1", text)
    return text.replace("**", "").strip()


def tables(path, header_start):
    """Every table whose header row starts with `header_start`: (section heading, rows)."""
    out, rows, inside, section = [], None, False, ""
    for line in path.read_text().splitlines():
        if line.startswith("## "):
            section = line[3:].strip()
        if not inside:
            if line.startswith("| " + header_start):
                inside, rows = True, []
            continue
        if line.startswith("|---"):
            continue
        if not line.startswith("|"):
            out.append((section, rows))
            inside = False
            continue
        rows.append([strip_md(c) for c in line.strip().strip("|").split("|")])
    if inside:
        out.append((section, rows))
    return out


def infobox(path):
    """The page's infobox fields (`Key: value` lines), first of each."""
    text = path.read_text()
    m = re.search(r"```infobox\n(.*?)```", text, re.S)
    out = {}
    for line in (m.group(1) if m else "").splitlines():
        if ":" in line and not line.startswith("#"):
            k, v = line.split(":", 1)
            out.setdefault(k.strip(), strip_md(v))
    return out


NUM = r"(\d[\d,]*(?:\.\d+)?)"


def span(text):
    """`[lo, hi]` from "3", "3 to 12", "1,500", "61+", "8 to 16 (clubs)"; None if no number."""
    text = text.replace("—", "").strip()
    m = re.search(NUM + r"(?:\s*(?:to|-|–)\s*" + NUM + r")?", text)
    if not m:
        return None
    lo = float(m.group(1).replace(",", ""))
    hi = float(m.group(2).replace(",", "")) if m.group(2) else lo
    lo, hi = (int(lo) if lo.is_integer() else lo), (int(hi) if hi.is_integer() else hi)
    return [lo, hi]


def danger(text):
    m = re.search(r"(\d)\s*/\s*5", text or "")
    return int(m.group(1)) if m else None


def drops(text):
    if not text:
        return []
    return [slug(d) for d in re.split(r",|\band\b", text) if slug(d)]


def armour(text):
    t = (text or "").lower()
    for word, kind in [
        ("plate", "heavy"),
        ("mail", "medium"),
        ("leather", "light"),
        ("padded", "light"),
        ("light", "light"),
        ("robe", "none"),
        ("none", "none"),
    ]:
        if word in t:
            return kind
    return "none"


def foe(fid, name, family, kind, level, health, poise, damage, xp, **extra):
    rec = {
        "id": fid,
        "name": name,
        "family": family,
        "type": kind,
        "level": level,
        "health": health,
        "poise": poise,
        "damage": damage,
        "xp": xp,
    }
    rec.update({k: v for k, v in extra.items() if v not in (None, [], "")})
    return rec


def creature_foes():
    out = []
    skip = {"index.md", "bosses.md", "human-enemies.md"}
    for page in sorted((WIKI / "creatures").glob("*.md")):
        if page.name in skip:
            continue
        box = infobox(page)
        family = slug(page.stem)
        found = tables(page, "Kind | Level | Health")
        if not found:
            continue
        for _, rows in found[:1]:
            for r in rows:
                if len(r) < 6:
                    continue
                level, health = span(r[1]), span(r[2])
                if not level or not health:
                    continue
                name = re.sub(r"\s*\([^)]*\)", "", r[0]).strip()
                out.append(
                    foe(
                        slug(r[0]),
                        name,
                        family,
                        box.get("Type", "Beast").lower(),
                        level,
                        health,
                        span(r[3]) or [0, 0],
                        span(r[4]) or [0, 0],
                        span(r[5]) or [0, 0],
                        danger=danger(box.get("Danger")),
                        drops=drops(box.get("Drops")),
                        page=f"creatures/{page.name}",
                        quest=(re.search(r"\(([^)]*)\)", r[0]) or [None, None])[1],
                    )
                )
    return out


def human_foes():
    page = WIKI / "creatures" / "human-enemies.md"
    out = []
    for section, rows in tables(page, "Enemy | Level"):
        for r in rows:
            if len(r) < 8:
                continue
            level, health = span(r[1]), span(r[2])
            if not level or not health:
                continue
            out.append(
                foe(
                    slug(r[0]),
                    r[0],
                    slug(section) or "people",
                    "people",
                    level,
                    health,
                    span(r[3]) or [0, 0],
                    span(r[4]) or [0, 0],
                    span(r[7]) or [0, 0],
                    armour=armour(r[5]),
                    tactics=r[6],
                    page="creatures/human-enemies.md",
                )
            )
    return out


def boss_foes():
    page = WIKI / "creatures" / "bosses.md"
    out = []
    for section, rows in tables(page, "Boss | Where"):
        for r in rows:
            if len(r) < 5:
                continue
            level = span(r[2])
            if not level:
                continue
            lv = level[0]
            health = span(r[3])
            # Not given for bosses: what a fighter of their level hits for (the human enemies'
            # bandit-to-commissar line, about 2 + 0.9 a level), half their health in poise
            # (capped), and the experience of five foes of their level.
            dmg = [round(2 + 0.8 * lv), round(4 + 1.0 * lv)]
            rec = foe(
                slug(r[0]),
                re.sub(r"^The ", "the ", r[0]) if r[0].startswith("The ") else r[0],
                "boss",
                "boss",
                [lv, lv],
                [health[0], health[0]] if health else [0, 0],
                [min(400, round((health[0] if health else 0) * 0.5))] * 2,
                dmg,
                [lv * 50, lv * 50],
                boss=True,
                where=r[1],
                beat_with=r[4],
                unharmable=None if health else True,
                note="damage, poise and xp filled in (the wiki gives a boss's level and health)",
                page="creatures/bosses.md",
            )
            out.append(rec)
    return out


def zones():
    out = []
    for kind, folder in [("region", "regions"), ("dungeon", "dungeons")]:
        for page in sorted((WIKI / "world" / folder).glob("*.md")):
            box = infobox(page)
            lv = span(box.get("Levels", "")) or span(box.get("Level", ""))
            if not lv:
                continue
            title = page.read_text().splitlines()[0].lstrip("# ").strip()
            rec = {
                "id": slug(page.stem),
                "name": title,
                "type": kind,
                "levels": lv,
                "page": f"world/{folder}/{page.name}",
            }
            if box.get("Region"):
                rec["region"] = slug(box["Region"])
            if box.get("Boss"):
                rec["boss"] = box["Boss"]
            out.append(rec)
    return out


def main():
    foes = creature_foes() + human_foes() + boss_foes()
    # The same name in two families (a wolf's pack leader, a jackal's): each under its
    # family's name.
    count = {}
    for f in foes:
        count[f["id"]] = count.get(f["id"], 0) + 1
    for f in foes:
        if count[f["id"]] > 1:
            f["id"] = f"{f['family']}_{f['id']}"
    zs = zones()
    if len(foes) < 40 or len(zs) < 10:
        sys.exit(f"too few: {len(foes)} foes, {len(zs)} zones")
    for z in zs:
        z["kind"] = "zone"
    doc = {
        "kind": "foe",
        "about": "Foes and zones from the player wiki (generated by crates/rpg/data/"
        "foes_from_wiki.py: do not edit by hand). A foe's level, health, poise, damage (a hit) "
        "and xp are [lo, hi]: met at a level inside its range it gets the numbers at the same "
        "point of theirs. A zone (a region or dungeon) says what level its foes are met at.",
        "records": foes + zs,
    }
    OUT.write_text(json.dumps(doc, indent=1, ensure_ascii=False) + "\n")
    print(f"{OUT.relative_to(ROOT)}: {len(foes)} foes, {len(zs)} zones")


if __name__ == "__main__":
    main()
