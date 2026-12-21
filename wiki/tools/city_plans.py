#!/usr/bin/env python3
"""District plans for the city pages: wiki/src/images/cities/plans/<city>.svg.

    python3 wiki/tools/city_plans.py            # every city
    python3 wiki/tools/city_plans.py tessara    # one

Each plan is a schematic, north up, drawn from the district pages' "Position" rows: where each
district lies, how big it is against its neighbours, where the walls, water and main roads run.
It is the sheet a 3D build of the city follows (as Vantress followed its labelled map), so
keep it in step with the pages. A city is a list of shapes in CITIES below, on a 900 x 900
field; the legend is written from the same list.

Shapes (angles in degrees, 0 = north, clockwise):
    ("disc", cx, cy, r)                    ("sector", cx, cy, r0, r1, a0, a1)
    ("poly", [(x, y), ...])                ("blob", [(x, y), ...])   smooth closed curve
    ("rect", x, y, w, h)
Lines: ("road", pts), ("wall", pts), ("river", pts), ("ring", cx, cy, r), ("chain", pts),
       ("bridge", pts), ("rail", pts); pts may end with "close".
"""

import html
import math
import os
import sys

OUT = os.path.join(os.path.dirname(os.path.dirname(os.path.abspath(__file__))), "src", "images", "cities", "plans")

INK = "#3a2f25"
PAPER = "#efe4c8"
FILL = {
    "market": "#dcb765",
    "civic": "#c99a5b",
    "rich": "#b7c9a0",
    "homes": "#dcc7a6",
    "poor": "#bfa588",
    "industry": "#a59c8f",
    "holy": "#ece3c6",
    "military": "#b98a78",
    "water": "#9fbccb",
    "green": "#a9bb86",
    "farm": "#c8cf96",
    "hidden": "#8f8aa0",
    "craft": "#cdae82",
    "night": "#6f6a86",
    "rock": "#b3aa9a",
    "sand": "#e3cf9c",
    "sky": "#d4e3ea",
    "magic": "#b9a7c9",
    "port": "#8fb0b0",
    "void": "#d9ceb2",
}
KIND_NAMES = {
    "market": "Markets and trade",
    "civic": "Government and law",
    "rich": "Wealthy quarters",
    "homes": "Homes and workshops",
    "poor": "Poor quarters",
    "industry": "Industry and yards",
    "holy": "Sacred ground",
    "military": "Garrison",
    "water": "Water",
    "green": "Gardens and wild ground",
    "farm": "Farms",
    "hidden": "Hidden or underground",
    "craft": "Crafts",
    "night": "The night city",
    "rock": "Rock and stone",
    "sand": "Sand and open ground",
    "sky": "Open air",
    "magic": "Magic works",
    "port": "Docks and harbours",
    "void": "Open ground",
}


def pol(cx, cy, r, a):
    t = math.radians(a - 90)
    return cx + r * math.cos(t), cy + r * math.sin(t)


def sector_path(cx, cy, r0, r1, a0, a1):
    while a1 <= a0:
        a1 += 360
    large = 1 if a1 - a0 > 180 else 0
    x0, y0 = pol(cx, cy, r1, a0)
    x1, y1 = pol(cx, cy, r1, a1)
    x2, y2 = pol(cx, cy, r0, a1)
    x3, y3 = pol(cx, cy, r0, a0)
    if r0 <= 0:
        return "M%.1f %.1f L%.1f %.1f A%.1f %.1f 0 %d 1 %.1f %.1f Z" % (cx, cy, x0, y0, r1, r1, large, x1, y1)
    return "M%.1f %.1f A%.1f %.1f 0 %d 1 %.1f %.1f L%.1f %.1f A%.1f %.1f 0 %d 0 %.1f %.1f Z" % (
        x0, y0, r1, r1, large, x1, y1, x2, y2, r0, r0, large, x3, y3)


def smooth(pts, closed=True):
    """A Catmull-Rom curve through the points, as cubic Beziers."""
    n = len(pts)
    if n < 3:
        return "M" + " L".join("%.1f %.1f" % p for p in pts)
    out = ["M%.1f %.1f" % pts[0]]
    rng = range(n) if closed else range(n - 1)
    for i in rng:
        p0 = pts[(i - 1) % n] if closed or i > 0 else pts[i]
        p1 = pts[i]
        p2 = pts[(i + 1) % n]
        p3 = pts[(i + 2) % n] if closed or i + 2 < n else p2
        c1 = (p1[0] + (p2[0] - p0[0]) / 6, p1[1] + (p2[1] - p0[1]) / 6)
        c2 = (p2[0] - (p3[0] - p1[0]) / 6, p2[1] - (p3[1] - p1[1]) / 6)
        out.append("C%.1f %.1f %.1f %.1f %.1f %.1f" % (c1[0], c1[1], c2[0], c2[1], p2[0], p2[1]))
    if closed:
        out.append("Z")
    return " ".join(out)


def shape_path(s):
    k = s[0]
    if k == "disc":
        _, cx, cy, r = s
        return "M%.1f %.1f a%.1f %.1f 0 1 0 %.1f 0 a%.1f %.1f 0 1 0 %.1f 0 Z" % (cx - r, cy, r, r, 2 * r, r, r, -2 * r), (cx, cy)
    if k == "sector":
        _, cx, cy, r0, r1, a0, a1 = s
        while a1 <= a0:
            a1 += 360
        return sector_path(cx, cy, r0, r1, a0, a1), pol(cx, cy, (r0 + r1) / 2, (a0 + a1) / 2)
    if k == "rect":
        _, x, y, w, h = s
        return "M%.1f %.1f h%.1f v%.1f h%.1f Z" % (x, y, w, h, -w), (x + w / 2, y + h / 2)
    pts = s[1]
    cx = sum(p[0] for p in pts) / len(pts)
    cy = sum(p[1] for p in pts) / len(pts)
    if k == "blob":
        return smooth(pts), (cx, cy)
    return "M" + " L".join("%.1f %.1f" % p for p in pts) + " Z", (cx, cy)


def line_path(pts, curved):
    closed = pts and pts[-1] == "close"
    if closed:
        pts = pts[:-1]
    if curved:
        return smooth(pts, closed)
    return "M" + " L".join("%.1f %.1f" % p for p in pts) + (" Z" if closed else "")


LINE_STYLE = {
    "road": 'stroke="#7a5d3c" stroke-width="5" stroke-linecap="round" fill="none" opacity="0.85"',
    "lane": 'stroke="#7a5d3c" stroke-width="2.4" stroke-linecap="round" fill="none" opacity="0.8" stroke-dasharray="7 5"',
    "wall": 'stroke="%s" stroke-width="5" fill="none" stroke-linejoin="round"' % INK,
    "river": 'stroke="#7fa3b6" stroke-width="14" stroke-linecap="round" fill="none"',
    "stream": 'stroke="#7fa3b6" stroke-width="6" stroke-linecap="round" fill="none"',
    "chain": 'stroke="%s" stroke-width="4" fill="none" stroke-dasharray="3 7" stroke-linecap="round"' % INK,
    "bridge": 'stroke="%s" stroke-width="3" fill="none" stroke-dasharray="2 4"' % INK,
    "rail": 'stroke="%s" stroke-width="2.4" fill="none" stroke-dasharray="12 4 2 4"' % INK,
    "edge": 'stroke="%s" stroke-width="2" fill="none" stroke-dasharray="1 5" stroke-linecap="round"' % INK,
}


def esc(t):
    return html.escape(t, quote=True)


def render(key, city):
    W, H = 1400, 900
    o = []
    o.append('<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 %d %d" font-family="Georgia, \'Times New Roman\', serif">' % (W, H))
    o.append('<title>%s: district plan</title>' % esc(city["title"]))
    o.append('<defs><pattern id="hatch" width="8" height="8" patternUnits="userSpaceOnUse" patternTransform="rotate(45)">'
             '<line x1="0" y1="0" x2="0" y2="8" stroke="%s" stroke-width="1.4" opacity="0.45"/></pattern>'
             '<radialGradient id="vig" cx="50%%" cy="50%%" r="75%%"><stop offset="60%%" stop-color="#000" stop-opacity="0"/>'
             '<stop offset="100%%" stop-color="#5b4326" stop-opacity="0.28"/></radialGradient></defs>' % INK)
    o.append('<rect width="%d" height="%d" fill="%s"/>' % (W, H, PAPER))
    ground = city.get("ground")
    if ground:
        o.append('<rect x="0" y="0" width="900" height="900" fill="%s" opacity="0.55"/>' % FILL.get(ground, ground))
    legend = []
    used = []
    marks = []
    n = 0
    # districts first, then lines, then numbers and words, so nothing covers a label
    order = [i for i in city["shapes"] if i[0] in FILL] + [i for i in city["shapes"] if i[0] not in FILL]
    for item in order:
        kind = item[0]
        if kind in LINE_STYLE or kind == "ring":
            if kind == "ring":
                _, cx, cy, r = item[:4]
                style = LINE_STYLE[item[4] if len(item) > 4 else "wall"]
                o.append('<circle cx="%.1f" cy="%.1f" r="%.1f" %s/>' % (cx, cy, r, style))
            else:
                curved = kind in ("river", "stream", "chain") or (len(item) > 2 and item[2] == "curve")
                if kind in ("river", "stream"):
                    o.append('<path d="%s" %s/>' % (line_path(list(item[1]), curved), LINE_STYLE[kind].replace("#7fa3b6", "#5f8497").replace('width="14"', 'width="17"').replace('width="6"', 'width="8"')))
                o.append('<path d="%s" %s/>' % (line_path(list(item[1]), curved), LINE_STYLE[kind]))
            continue
        if kind == "text":
            _, x, y, text = item[:4]
            size = item[4] if len(item) > 4 else 15
            marks.append('<text x="%.1f" y="%.1f" font-size="%d" font-style="italic" fill="%s" text-anchor="middle" stroke="%s" stroke-width="4" stroke-opacity="0.75" paint-order="stroke">%s</text>' % (x, y, size, INK, PAPER, esc(text)))
            continue
        # a district: (fill kind, shape, name, note[, options])
        fill, shape, name, note = item[:4]
        opt = item[4] if len(item) > 4 else {}
        d, (lx, ly) = shape_path(shape)
        if "at" in opt:
            lx, ly = opt["at"]
        colour = FILL[fill]
        o.append('<path d="%s" fill="%s" fill-opacity="%s" stroke="%s" stroke-width="2" stroke-linejoin="round"/>' % (d, colour, opt.get("alpha", 1), INK))
        if fill in ("hidden", "night") or opt.get("hatch"):
            o.append('<path d="%s" fill="url(#hatch)" stroke="none"/>' % d)
        if fill not in used:
            used.append(fill)
        if name:
            n += 1
            legend.append((n, name, note, colour))
            marks.append('<circle cx="%.1f" cy="%.1f" r="13" fill="%s" stroke="%s" stroke-width="1.6"/>' % (lx, ly, PAPER, INK))
            marks.append('<text x="%.1f" y="%.1f" font-size="14" font-weight="bold" fill="%s" text-anchor="middle">%d</text>' % (lx, ly + 5, INK, n))
    # frame, compass, scale
    o.append('<rect x="0" y="0" width="900" height="900" fill="url(#vig)"/>')
    o.extend(marks)
    o.append('<rect x="6" y="6" width="888" height="888" fill="none" stroke="%s" stroke-width="2.5"/>' % INK)
    cx, cy = city.get("compass") or (840, 70)
    if city.get("compass", True) is not False:
        o.append('<g transform="translate(%d %d)"><path d="M0 -34 L8 0 L0 34 L-8 0 Z" fill="%s"/><path d="M-22 0 L0 -6 L22 0 L0 6 Z" fill="%s" opacity="0.55"/>'
                 '<text y="-40" font-size="16" font-weight="bold" text-anchor="middle" fill="%s">N</text></g>' % (cx, cy, INK, INK, INK))
    sx, sy = city.get("scale_at", (40, 862))
    px, label = city.get("scale", (100, "500 m"))
    o.append('<g transform="translate(%d %d)"><path d="M0 0 h%d M0 -6 v12 M%d -6 v12 M%.1f -4 v8" stroke="%s" stroke-width="2.4" fill="none"/>'
             '<text x="%.1f" y="-10" font-size="14" text-anchor="middle" fill="%s">%s</text></g>' % (sx, sy, px, px, px / 2, INK, px / 2, INK, esc(label)))
    # legend panel
    x0 = 925
    o.append('<text x="%d" y="48" font-size="30" font-weight="bold" fill="%s">%s</text>' % (x0, INK, esc(city["title"])))
    o.append('<text x="%d" y="74" font-size="16" font-style="italic" fill="%s">%s</text>' % (x0, INK, esc(city.get("sub", "District plan, north up"))))
    o.append('<line x1="%d" y1="86" x2="1375" y2="86" stroke="%s" stroke-width="1.6"/>' % (x0, INK))
    y = 112
    step = min(36, max(25, int(650 / max(1, len(legend)))))
    for num, name, note, colour in legend:
        o.append('<rect x="%d" y="%d" width="24" height="18" fill="%s" stroke="%s" stroke-width="1.4"/>' % (x0, y - 14, colour, INK))
        o.append('<text x="%d" y="%d" font-size="13" font-weight="bold" text-anchor="middle" fill="%s">%d</text>' % (x0 + 12, y, INK, num))
        o.append('<text x="%d" y="%d" font-size="16" font-weight="bold" fill="%s">%s</text>' % (x0 + 34, y, INK, esc(name)))
        if note and step >= 30:
            o.append('<text x="%d" y="%d" font-size="12.5" font-style="italic" fill="%s" opacity="0.9">%s</text>' % (x0 + 34, y + 14, INK, esc(note)))
        y += step
    # key of line kinds
    keys = city.get("keys", [])
    ky = 880 - 20 * len(keys)
    for kind, text in keys:
        o.append('<path d="M%d %d h46" %s/>' % (x0, ky - 5, LINE_STYLE[kind]))
        o.append('<text x="%d" y="%d" font-size="13" fill="%s">%s</text>' % (x0 + 58, ky, INK, esc(text)))
        ky += 20
    o.append("</svg>")
    os.makedirs(OUT, exist_ok=True)
    path = os.path.join(OUT, key + ".svg")
    with open(path, "w", encoding="utf-8") as f:
        f.write("\n".join(o) + "\n")
    return path


C = (450, 450)


def spokes(cx, cy, r0, r1, angles, kind="road"):
    return [(kind, [pol(cx, cy, r0, a), pol(cx, cy, r1, a)]) for a in angles]


def oval(cx, cy, rx, ry, n=20, wobble=0.0, seed=0):
    """Points of an oval for a "blob"; wobble (0..0.2) roughens it the same way every run."""
    pts = []
    for i in range(n):
        a = 2 * math.pi * i / n
        k = 1 + wobble * math.sin(3 * a + seed) * math.cos(5 * a + 2 * seed)
        pts.append((cx + rx * k * math.cos(a), cy + ry * k * math.sin(a)))
    return pts


CITIES = {}

CITIES["gilded-ascent"] = {
    "title": "The Gilded Ascent",
    "ground": "farm",
    "scale": (120, "1 km"),
    "keys": [("wall", "The three Toll Rings"), ("road", "The five roads"), ("chain", "Sky City's Golden chain")],
    "shapes": [
        ("poor", ("sector", 450, 450, 392, 436, 185, 300), "The Lowmarket", "Outside the walls; no seal asked"),
        ("industry", ("sector", 450, 450, 340, 386, 0, 359.9), "The customs yards", "Between the First and Second Rings", {"at": pol(450, 450, 363, 45)}),
        ("green", ("sector", 450, 450, 290, 334, 0, 359.9), "The Glacis", "Bare grass; nothing may be built", {"at": pol(450, 450, 312, 225)}),
        ("farm", ("disc", 450, 450, 284), "", ""),
        ("poor", ("sector", 450, 450, 176, 284, 275, 40), "The Backs", "Tenements and stair-courts"),
        ("craft", ("sector", 450, 450, 176, 232, 245, 275), "Sealwrights' Row", "Die cutters, and forgers"),
        ("rich", ("sector", 450, 450, 176, 284, 100, 160), "Gable Hill", "Town houses of silver and gold"),
        ("civic", ("sector", 450, 450, 176, 236, 165, 195), "The Mint of Seals", "Coin and seals, behind triple doors", {"at": pol(450, 450, 208, 188)}),
        ("market", ("sector", 450, 450, 112, 170, 0, 359.9), "The Ring", "Five caravan yards; the Caravanserai", {"at": pol(450, 450, 141, 315)}),
        ("market", ("disc", 450, 450, 106), "The Commons", "Tier 1: clay seal", {"at": pol(450, 450, 94, 200)}),
        ("market", ("disc", 450, 450, 82), "The Weighhouse", "Tier 2: copper", {"at": pol(450, 450, 71, 150)}),
        ("craft", ("disc", 450, 450, 60), "The Bonded Halls", "Tier 3: silver", {"at": pol(450, 450, 50, 100)}),
        ("civic", ("disc", 450, 450, 40), "The Ledger Floor", "Tier 4: gold", {"at": pol(450, 450, 30, 40)}),
        ("holy", ("disc", 450, 450, 18), "The Summit", "Tier 5: glass. The Court of Seals", {"at": (450, 450)}),
        ("industry", ("disc", 745, 450, 30), "The Anchorage", "Where the Golden chain comes down", {"at": (752, 470)}),
        ("ring", 450, 450, 388), ("ring", 450, 450, 337), ("ring", 450, 450, 287),
        *spokes(450, 450, 108, 445, [0, 90, 135, 270, 180]),
        ("chain", [(745, 450), (800, 400), (860, 330), (895, 280)]),
        ("text", 450, 28, "Bell Gate: north to the Valley and Keth Veyra", 14),
        ("text", 450, 884, "The Fifth Gate: the Black Track", 14),
        ("text", 100, 438, "Downs Gate", 14),
        ("text", 838, 480, "Quarry Gate", 14),
        ("text", 780, 800, "Glass Gate", 14),
        ("text", 838, 262, "to Sky City", 14),
    ],
}

CITIES["sky-city"] = {
    "title": "Sky City",
    "sub": "District plan from above, north up. Lower rings lie outside higher ones",
    "ground": "sky",
    "scale": (150, "500 m"),
    "keys": [("chain", "The three anchor chains"), ("bridge", "Rope bridge to the Little Sister"),
             ("lane", "The Back Stair and the lifts"), ("edge", "The Hanging Market, underneath")],
    "shapes": [
        ("industry", ("blob", oval(450, 400, 300, 205, 24, 0.05, 1)), "The Net Ring", "Fourth ring: cloud nets and cisterns", {"at": (450, 585)}),
        ("homes", ("blob", oval(450, 400, 248, 164, 24, 0.04, 2)), "The Galleries", "Third ring: streets cut into the rock", {"at": (450, 545)}),
        ("farm", ("blob", oval(452, 400, 196, 126, 24, 0.03, 3)), "The Glasshouse Ring", "Second ring: farms under glass", {"at": (450, 506)}),
        ("rich", ("blob", oval(455, 400, 146, 90, 24, 0.02, 4)), "The Promenade", "First ring: villas, pools, canals", {"at": (450, 470)}),
        ("civic", ("blob", oval(450, 400, 98, 54, 20)), "The Crown", "The top: Three Anchors House, the Long Water", {"at": (425, 400)}),
        ("magic", ("blob", [(520, 372), (566, 380), (598, 400), (566, 420), (520, 428), (506, 400)]), "The Stormcrown", "Windward tip: lightning terraces", {"at": (552, 400)}),
        ("military", ("disc", 660, 262, 20), "Iron House", "North-east chainhead: the soldiers' winch", {"at": (660, 262)}),
        ("market", ("disc", 152, 400, 20), "The Gilt Capstan", "West chainhead: the bankers' winch", {"at": (152, 400)}),
        ("port", ("disc", 668, 536, 20), "The Aerie", "South-east chainhead: the sky-sailors' winch", {"at": (668, 536)}),
        ("rich", ("blob", oval(420, 700, 46, 30, 12, 0.06, 5)), "The Little Sister", "Islet: a duelling lawn above, a gaol below", {"at": (420, 700)}),
        ("hidden", ("blob", oval(150, 730, 96, 62, 20, 0.05, 6)), "The Hanging Market", "The underside, drawn apart: docks and lamps", {"at": (150, 730)}),
        ("chain", [(660, 262), (740, 190), (820, 120), (890, 50)]),
        ("chain", [(152, 400), (100, 440), (50, 500), (8, 570)]),
        ("chain", [(668, 536), (750, 610), (830, 700), (892, 790)]),
        ("bridge", [(432, 603), (425, 672)]),
        ("lane", [(450, 452), (462, 520), (455, 600)]),
        ("lane", [(360, 400), (300, 398), (232, 404), (172, 400)]),
        ("lane", [(545, 360), (600, 318), (645, 274)]),
        ("lane", [(560, 450), (615, 495), (655, 525)]),
        ("edge", oval(450, 400, 200, 120, 28) + ["close"]),
        ("text", 812, 150, "to Ironfoot Tor", 14),
        ("text", 96, 560, "down to the Anchorage", 14),
        ("text", 96, 578, "and the Gilded Ascent", 14),
        ("text", 800, 800, "to the Slipfield", 14),
        ("text", 150, 815, "hangs under the dotted line", 13),
        ("text", 760, 400, "prevailing storms", 14),
        ("text", 450, 180, "open sky: a mile of air below", 14),
    ],
}

CITIES["orath"] = {
    "title": "Orath",
    "sub": "District plan, north up. A wheel around the Hollow Crown",
    "ground": "sand",
    "scale": (100, "500 m"),
    "keys": [("road", "The four processional avenues"), ("stream", "The Four Waters"), ("wall", "The Pilgrim Wall and its nine gates"),
             ("lane", "The pilgrim roads"), ("edge", "Old Orath, underneath")],
    "shapes": [
        ("farm", ("blob", oval(450, 450, 430, 425, 28, 0.03, 2)), "The Basin Terraces", "Orchards, granaries, the White Cut", {"at": (760, 745)}),
        ("market", ("sector", 450, 450, 262, 322, 0, 359.9), "The Outer Round", "Lamp Market, baths, Tent Fields", {"at": pol(450, 450, 292, 135)}),
        ("homes", ("sector", 450, 450, 96, 262, 22, 68), "The Fifth Quarter", "Four wedges between the precincts", {"at": pol(450, 450, 200, 38)}),
        ("homes", ("sector", 450, 450, 96, 262, 112, 158), "", ""),
        ("homes", ("sector", 450, 450, 96, 262, 202, 248), "", ""),
        ("homes", ("sector", 450, 450, 96, 262, 292, 338), "", ""),
        ("holy", ("sector", 450, 450, 96, 262, 68, 112), "The Dawn Steps", "The Solitary Light: stairs, schools, oath courts", {"at": pol(450, 450, 200, 80)}),
        ("rock", ("sector", 450, 450, 96, 262, 338, 22), "The Underchoir", "The Deep Choir: name halls, burial galleries", {"at": pol(450, 450, 200, 350)}),
        ("port", ("sector", 450, 450, 96, 262, 158, 202), "The Returning Yards", "The Returning Road: courtyard hostels", {"at": pol(450, 450, 200, 170)}),
        ("military", ("sector", 450, 450, 96, 262, 248, 292), "The Ash Gardens", "The Covenant of Ash: hospitals, ovens", {"at": pol(450, 450, 200, 260)}),
        ("civic", ("sector", 450, 450, 54, 96, 0, 359.9), "The Shared Ring", "Courts, archives, the Plain House, the Keyhouse", {"at": pol(450, 450, 75, 315)}),
        ("holy", ("disc", 450, 450, 50), "The Hollow Crown", "Seven terraces around the First Spring", {"at": (450, 432)}),
        ("water", ("disc", 450, 450, 10), "", ""),
        ("hidden", ("blob", oval(120, 120, 62, 44, 14, 0.05, 3)), "Old Orath", "Beneath everything, drawn apart", {"at": (120, 120)}),
        ("water", ("blob", oval(196, 716, 26, 16, 10, 0.08, 1)), "The Last Pool", "Where the waters end", {"at": (196, 716)}),
        ("ring", 450, 450, 322),
        *spokes(450, 450, 52, 322, [0, 90, 180, 270]),
        *spokes(450, 450, 322, 440, [0, 90, 270], "lane"),
        ("lane", [pol(450, 450, 322, 180), pol(450, 450, 440, 180)]),
        ("lane", [pol(450, 450, 322, 168), pol(450, 450, 440, 160)]),
        ("lane", [pol(450, 450, 322, 192), pol(450, 450, 440, 200)]),
        ("stream", [pol(450, 450, 52, 45), pol(450, 450, 150, 40), pol(450, 450, 260, 48), pol(450, 450, 380, 44)]),
        ("stream", [pol(450, 450, 52, 135), pol(450, 450, 150, 140), pol(450, 450, 260, 132), pol(450, 450, 380, 136)]),
        ("stream", [pol(450, 450, 52, 225), pol(450, 450, 150, 220), pol(450, 450, 260, 228), (230, 690), (200, 712)]),
        ("stream", [pol(450, 450, 52, 315), pol(450, 450, 150, 320), pol(450, 450, 250, 312), (240, 330), (150, 450), (140, 600), (186, 706)]),
        ("edge", oval(450, 450, 150, 150, 28) + ["close"]),
        ("text", 450, 22, "North Gate: to the Valley", 14),
        ("text", 806, 432, "East Gate:", 14), ("text", 806, 450, "to the Tollands", 14),
        ("text", 450, 888, "The three southern gates: the caravan roads", 14),
        ("text", 92, 432, "West Gate:", 14), ("text", 92, 450, "to the marsh", 14),
        ("text", 700, 196, "First Water", 13), ("text", 716, 716, "Second Water", 13),
        ("text", 300, 640, "Third Water", 13), ("text", 196, 300, "Fourth Water", 13),
        ("text", 120, 186, "under the dotted line", 13),
        ("text", 818, 560, "the Seven Granaries", 13),
        ("text", 640, 60, "Camp of the Unconvinced", 13),
    ],
}

_RV = {1: (48, 441), 2: (182, 238), 3: (319, 201), 4: (624, 163), 5: (609, 291), 6: (791, 351), 7: (431, 411),
       8: (398, 535), 9: (246, 478), 10: (158, 566), 11: (563, 486), 12: (765, 606), 13: (504, 690), 14: (214, 700)}


def _rv_tunnel(a, b, bend=0):
    (x0, y0), (x1, y1) = _RV[a], _RV[b]
    mx, my = (x0 + x1) / 2, (y0 + y1) / 2
    dx, dy = x1 - x0, y1 - y0
    n = math.hypot(dx, dy) or 1
    return ("lane", [(x0, y0), (mx - dy / n * bend, my + dx / n * bend), (x1, y1)], "curve")


CITIES["rillvault"] = {
    "title": "Rillvault",
    "sub": "District plan, north up. Fourteen cavern systems, all underground",
    "ground": "rock",
    "scale": (100, "300 m"),
    "keys": [("lane", "Tunnels"), ("stream", "Spring channels"), ("river", "The Export Canal")],
    "shapes": [
        ("port", ("blob", oval(48, 441, 26, 34, 10, 0.05, 1)), "The Outer Trade Gate", "The door to the surface"),
        ("magic", ("blob", oval(182, 238, 96, 92, 18, 0.1, 2)), "The Great Glowgroves", "Mushroom forests and the Three Mothers"),
        ("green", ("blob", oval(319, 181, 58, 44, 14, 0.08, 3)), "The Spore Nurseries", "Seedling beds, mycelium banks"),
        ("water", ("blob", oval(624, 143, 62, 44, 14, 0.08, 4)), "The Headworks", "The spring and the Dividing Weir"),
        ("farm", ("blob", oval(609, 281, 120, 56, 18, 0.06, 5)), "The Crop Tunnels", "Giant roots, beans, cave vines"),
        ("water", ("blob", oval(801, 361, 46, 74, 14, 0.08, 6)), "The Water Gardens", "Fish, eels and watercress in thirty pools"),
        ("market", ("blob", oval(431, 411, 64, 46, 14, 0.06, 7)), "The Confluence Market", "Where every tunnel and stream meets"),
        ("civic", ("disc", 398, 535, 42), "The Assembly and Water Court", "Two rings of delegates"),
        ("craft", ("blob", oval(246, 478, 58, 40, 14, 0.06, 9)), "The Fermentation Halls", "Common kitchens, ale, pickles"),
        ("industry", ("blob", oval(158, 566, 72, 42, 14, 0.06, 10)), "The Keeping Galleries", "Drying, smoking, the Cold Vaults"),
        ("homes", ("blob", oval(573, 486, 78, 58, 16, 0.07, 11)), "The Garden Warrens", "A hundred and twelve garden courts"),
        ("rich", ("blob", oval(765, 606, 76, 64, 16, 0.07, 12)), "The Lantern Gardens", "Baths, gardens, the Singing Grotto"),
        ("port", ("blob", oval(504, 680, 104, 34, 14, 0.05, 13)), "The Export Canal", "Packing halls and the Long Quay"),
        ("holy", ("disc", 214, 700, 56), "The Seed Archive", "Forty thousand drawers; the Root Ledger"),
        ("river", [(250, 760), (360, 728), (520, 730), (680, 770), (790, 830), (892, 880)]),
        ("stream", [(624, 163), (640, 240), (560, 330), (470, 380), (431, 411)]),
        ("stream", [(700, 300), (780, 320), (801, 361), (790, 480), (765, 606)]),
        ("stream", [(431, 411), (410, 470), (398, 535), (420, 620), (470, 712)]),
        ("stream", [(280, 300), (350, 350), (431, 411)]),
        ("stream", [(573, 486), (640, 560), (650, 660), (640, 752)]),
        _rv_tunnel(1, 9, 20), _rv_tunnel(1, 2, -30), _rv_tunnel(2, 3, -10), _rv_tunnel(3, 7, 10), _rv_tunnel(3, 4, -30),
        _rv_tunnel(9, 7, -10), _rv_tunnel(9, 10, 10), _rv_tunnel(10, 14, 10), _rv_tunnel(10, 13, 40), _rv_tunnel(7, 11, 12),
        _rv_tunnel(7, 5, -14), _rv_tunnel(8, 11, -10), _rv_tunnel(11, 12, 12), _rv_tunnel(11, 6, -10), _rv_tunnel(8, 13, 10),
        _rv_tunnel(14, 8, -24), _rv_tunnel(12, 13, 24), _rv_tunnel(2, 9, 16), _rv_tunnel(5, 6, -12),
        ("text", 86, 392, "to the Hollow Downs", 13),
        ("text", 812, 862, "to daylight, eleven miles", 13),
        ("text", 640, 88, "the Fall", 13),
        ("text", 450, 30, "Everything on this sheet is under the chalk of the Hollow Downs", 14),
        ("text", 705, 150, "Low Stair", 12), ("text", 800, 700, "Old Stage Door", 12),
        ("text", 760, 716, "(both to the Echo Galleries)", 12),
    ],
}

CITIES["veyrhold"] = {
    "title": "Veyrhold",
    "sub": "District plan from above, north up. Each ring inward is a terrace lower",
    "ground": "void",
    "scale": (110, "300 m"),
    "keys": [("rail", "The nine lifts"), ("road", "The Quarry Road and the Sledge Road"), ("lane", "The Great Stair"),
             ("wall", "The Rimwall")],
    "shapes": [
        ("rich", ("blob", oval(170, 170, 86, 62, 14, 0.06, 2)), "The Overlook", "The seven landlords' houses"),
        ("homes", ("blob", [(120, 330), (200, 215), (330, 150), (480, 120), (640, 150), (760, 230), (800, 330), (760, 380), (640, 300), (470, 262), (310, 290), (210, 370), (160, 420)]), "Sunledge", "The sunny rim: homes, markets, the Last Step", {"at": (470, 190)}),
        ("poor", ("blob", [(190, 700), (300, 740), (460, 770), (640, 750), (720, 800), (600, 866), (400, 872), (230, 840), (150, 770)]), "The Tailings", "Spoil heaps and the town on them", {"at": (430, 820)}),
        ("industry", ("blob", [(700, 690), (790, 600), (850, 620), (860, 720), (790, 790), (720, 760)]), "The stone yards", "Sawn, crated and sent west", {"at": (800, 700)}),
        ("craft", ("blob", oval(470, 480, 300, 226, 26, 0.03, 1)), "The First Cut", "Upper tiers: menders, the Common Hearths, the Wardhouse", {"at": (470, 282)}),
        ("industry", ("blob", oval(470, 485, 248, 182, 26, 0.03, 2)), "Chainmarket", "Middle tiers: lifts, warehouses, canteens", {"at": (300, 500)}),
        ("magic", ("blob", oval(472, 490, 194, 138, 26, 0.03, 3)), "The Binding Yards", "Lower tiers: enchanting chambers, the Assay Court", {"at": (470, 590)}),
        ("military", ("blob", oval(474, 492, 132, 86, 22, 0.04, 4)), "The Deep Court", "The quarry floor: testing grounds", {"at": (474, 492)}),
        ("green", ("blob", [(600, 300), (670, 318), (712, 366), (690, 392), (630, 360), (590, 330)]), "The Rest Houses", "A sheltered ledge: clinics and baths", {"at": (652, 345)}),
        ("hidden", ("blob", [(742, 452), (836, 440), (872, 470), (840, 506), (748, 506)]), "The Nine Shut Doors", "A sealed side-cut", {"at": (806, 474)}),
        ("rock", ("sector", 470, 487, 196, 300, 118, 160), "The Working Face", "Hushstone still cut for export", {"at": (640, 640)}),
        ("wall", oval(470, 480, 302, 228, 26, 0.03, 1) + ["close"], "curve"),
        ("rail", [(262, 392), (360, 450)]), ("rail", [(236, 470), (350, 490)]), ("rail", [(250, 560), (360, 530)]),
        ("rail", [(318, 640), (400, 560)]), ("rail", [(420, 688), (450, 570)]), ("rail", [(700, 560), (590, 520)]),
        ("lane", [(470, 262), (476, 330), (468, 400)]),
        ("road", [(8, 250), (90, 262), (150, 300)], "curve"),
        ("road", [(850, 690), (892, 700)]),
        ("road", [(620, 620), (700, 680), (760, 700)], "curve"),
        ("road", [(800, 330), (850, 300), (892, 250)], "curve"),
        ("text", 78, 236, "Quarry Road, west", 13), ("text", 78, 252, "to the Gilded Ascent", 13),
        ("text", 838, 232, "to the coast", 13),
        ("text", 474, 520, "Lift Nine only", 12),
        ("text", 300, 464, "the Nine Lifts", 12),
        ("text", 470, 40, "The quarry is four hundred feet deep. Colour in the pit is magic at work.", 14),
    ],
}

CITIES["second-city"] = {
    "title": "The Second City",
    "sub": "District plan, north up. Hatched districts are the Eaves, on the roofs",
    "ground": "void",
    "scale": (110, "400 m"),
    "keys": [("road", "The Great Boulevard"), ("wall", "The Old Wall"), ("chain", "The rooftop street and its night-sails"),
             ("bridge", "The Long Mole")],
    "shapes": [
        ("water", ("poly", [(0, 0), (250, 0), (190, 120), (150, 250), (140, 380), (120, 520), (150, 720), (210, 900), (0, 900)]), "", ""),
        ("port", ("poly", [(150, 250), (300, 240), (300, 730), (150, 720), (120, 520), (140, 380)]), "The Harbour", "Quays, the Long Mole, the Night Berth", {"at": (200, 560)}),
        ("civic", ("poly", [(300, 240), (480, 232), (480, 500), (300, 500)]), "The Courts", "The Magistracy, the Bridewell, the Lintel", {"at": (334, 272)}),
        ("market", ("poly", [(480, 232), (680, 240), (680, 500), (480, 500)]), "The Arcades", "Seven streets under glass", {"at": (640, 272)}),
        ("homes", ("poly", [(300, 500), (680, 500), (680, 730), (300, 730)]), "Lampward", "Terraces with locked attics", {"at": (360, 660)}),
        ("poor", ("poly", [(680, 240), (810, 250), (820, 730), (680, 730)]), "Wallside", "Tanneries, tenements, the Land Gate", {"at": (760, 300)}),
        ("hidden", ("blob", oval(480, 452, 120, 26, 16, 0.04, 2)), "The Dusk Stair", "The boundary, on the third floor", {"at": (560, 452), "alpha": 0.85}),
        ("night", ("blob", oval(360, 390, 52, 36, 14, 0.05, 3)), "The High Slates", "Vampire houses; the Sable Table", {"at": (350, 390), "alpha": 0.9}),
        ("night", ("blob", oval(440, 360, 44, 24, 12, 0.05, 4)), "The Red Exchange", "Blood, poisons, writs, names", {"at": (452, 360), "alpha": 0.9}),
        ("night", ("disc", 420, 300, 22), "The Pale Archive", "The necromancers' white tower", {"alpha": 0.9}),
        ("night", ("disc", 416, 418, 13), "The Quiet Bell", "The Last Writ, in the clock tower", {"alpha": 0.9}),
        ("night", ("blob", oval(580, 350, 84, 40, 16, 0.05, 5)), "The Hollow Market", "Over the Arcades' glass roofs", {"at": (590, 350), "alpha": 0.9}),
        ("night", ("blob", oval(600, 610, 170, 52, 20, 0.05, 6)), "The Moon Runs", "The werebeast clans' open roofs", {"at": (600, 610), "alpha": 0.9}),
        ("night", ("blob", oval(250, 330, 34, 20, 10, 0.05, 7)), "The Sail Lofts", "Riggers of the night-sails, all along the ridge", {"at": (250, 330), "alpha": 0.9}),
        ("road", [(170, 470), (300, 474), (480, 476), (680, 478), (816, 480)]),
        ("road", [(816, 480), (892, 470)]),
        ("wall", [(810, 250), (816, 480), (820, 730)]),
        ("wall", [(150, 250), (300, 240), (480, 232), (680, 240), (810, 250)]),
        ("wall", [(150, 720), (300, 730), (680, 730), (820, 730)]),
        ("bridge", [(150, 420), (90, 400), (40, 360), (20, 300)]),
        ("chain", [(190, 320), (250, 330), (340, 352), (440, 360), (560, 352), (680, 380), (760, 420), (808, 440)]),
        ("text", 60, 250, "The Night Berth", 13),
        ("text", 70, 600, "The Grey Coast", 15),
        ("text", 852, 452, "Land Gate", 13),
        ("text", 772, 420, "the Last Plank", 12),
        ("text", 210, 296, "the First Plank", 12),
        ("text", 450, 60, "Two cities, one above the other. The law of the street stops at the third floor.", 14),
    ],
}

CITIES["orravell"] = {
    "title": "Orravell",
    "sub": "Section through Avarren, seen from the south. Not a plan: up is up",
    "ground": "sky",
    "compass": False,
    "scale": (90, "300 m"),
    "keys": [("road", "The spiral street"), ("lane", "Concealed military stairs"), ("rail", "Root lifts"), ("chain", "Glider paths from Hushwing Station")],
    "shapes": [
        ("green", ("blob", [(40, 300), (120, 150), (300, 60), (450, 40), (620, 60), (790, 150), (860, 300), (800, 420), (640, 470), (450, 440), (260, 470), (100, 420)]), "The Sunward Canopy", "Temples, schools, command posts", {"at": (450, 100)}),
        ("farm", ("blob", [(110, 380), (260, 300), (450, 290), (640, 300), (790, 380), (740, 480), (600, 520), (450, 500), (300, 520), (160, 480)]), "The Garden Crown", "Orchards, hanging farms, officers' estates", {"at": (250, 400)}),
        ("homes", ("blob", [(150, 520), (300, 470), (450, 480), (600, 470), (750, 520), (720, 600), (580, 620), (450, 600), (320, 620), (180, 600)]), "The Great Boughs", "Nine residential limbs", {"at": (650, 545)}),
        ("industry", ("blob", [(130, 620), (250, 590), (380, 610), (392, 670), (270, 690), (150, 680)]), "The Working Boughs", "Crown Looms, Resin Houses, Permit Rows", {"at": (230, 642)}),
        ("rock", ("poly", [(392, 470), (508, 470), (520, 700), (560, 790), (340, 790), (380, 700)]), "", ""),
        ("holy", ("blob", oval(450, 530, 40, 52, 14)), "The Heartwood", "The Living Core, the Council, the last gate", {"at": (450, 530)}),
        ("craft", ("poly", [(382, 600), (518, 600), (522, 710), (378, 710)]), "The Lower Hearth", "Arsenal, March Stores, kitchens, inside the trunk", {"at": (450, 660)}),
        ("market", ("poly", [(250, 790), (340, 740), (560, 740), (650, 790)]), "The Rootcourt", "The gate, the market, the Prize Exchange", {"at": (450, 768)}),
        ("hidden", ("blob", [(200, 800), (340, 792), (560, 792), (700, 800), (640, 860), (450, 880), (260, 860)]), "The Rootways", "Water chambers, army roads, the Bound Rows", {"at": (450, 838)}),
        ("sand", ("poly", [(8, 790), (250, 790), (200, 800), (8, 812)]), "The Shade", "Muster Field, Tribute Yards, Unrooted Town", {"at": (100, 800)}),
        ("sand", ("poly", [(650, 790), (892, 790), (892, 812), (700, 800)]), "", ""),
        ("military", ("blob", oval(700, 300, 40, 18, 10, 0.05, 2)), "Hushwing Station", "The glider hangar, under a high limb", {"at": (700, 300)}),
        ("road", [(360, 760), (540, 720), (372, 680), (526, 640), (384, 600), (560, 560), (330, 520), (600, 470), (300, 400), (560, 300), (400, 200), (450, 130)], "curve"),
        ("lane", [(450, 790), (440, 720), (450, 584)]),
        ("lane", [(450, 478), (460, 380), (450, 290)]),
        ("rail", [(300, 792), (330, 700), (372, 640)]),
        ("rail", [(600, 792), (570, 700), (528, 640)]),
        ("chain", [(720, 312), (790, 420), (850, 560), (892, 700)]),
        ("edge", [(8, 790), (892, 790)]),
        ("text", 110, 832, "ground level", 12),
        ("text", 800, 250, "the closed northern limbs", 12),
        ("text", 800, 730, "to Kestrel Vale", 13),
        ("text", 450, 24, "Avarren: one tree, several kilometres across the crown", 14),
    ],
}

CITIES["tessara"] = {
    "title": "Tessara",
    "sub": "District plan, north up. Three river terraces and seven cascades",
    "ground": "green",
    "scale": (130, "500 m"),
    "scale_at": (40, 56),
    "keys": [("river", "The river and its cascades"), ("rail", "Tram routes"), ("bridge", "Bridges"), ("edge", "Service Vaults, underneath")],
    "shapes": [
        ("civic", ("blob", oval(490, 440, 44, 60, 14, 0.04, 2)), "Measure Forum", "The civic island; the Mnemeion", {"at": (490, 440)}),
        ("market", ("blob", [(250, 435), (310, 405), (410, 400), (430, 470), (390, 520), (280, 520)]), "Pattern Exchange", "The market under canopies", {"at": (340, 462)}),
        ("craft", ("blob", [(90, 300), (200, 285), (210, 365), (250, 430), (160, 470), (80, 420)]), "Menders' Steps", "Repair terraces", {"at": (150, 380)}),
        ("homes", ("blob", [(200, 280), (320, 250), (400, 200), (430, 300), (400, 390), (300, 400), (210, 360)]), "Common Courts", "Homes, school, baths", {"at": (320, 320)}),
        ("farm", ("blob", [(40, 150), (140, 80), (260, 90), (330, 160), (300, 250), (180, 270), (70, 240)]), "Living Terraces", "Automated farms", {"at": (180, 170)}),
        ("green", ("blob", [(560, 320), (650, 310), (780, 320), (800, 420), (720, 480), (600, 470), (550, 400)]), "Fitting Quarter", "Medicine", {"at": (680, 395)}),
        ("industry", ("blob", [(70, 540), (180, 500), (290, 530), (400, 540), (420, 640), (300, 690), (150, 680), (60, 630)]), "White Kilns", "Public industry", {"at": (230, 600)}),
        ("magic", ("blob", [(570, 520), (700, 500), (830, 530), (850, 640), (740, 690), (600, 670), (560, 600)]), "Closed Kilns", "The private invention houses", {"at": (710, 595)}),
        ("rich", ("blob", [(560, 170), (680, 120), (800, 150), (850, 230), (780, 300), (640, 300), (560, 250)]), "Sunward Gardens", "Gardens, villas, skiffs", {"at": (700, 215)}),
        ("port", ("blob", [(300, 710), (430, 690), (560, 690), (700, 710), (720, 780), (560, 810), (420, 810), (300, 780)]), "Rivergate", "The harbour and tram terminus", {"at": (380, 750)}),
        ("water", ("blob", oval(490, 110, 60, 34, 12, 0.05, 3)), "Cascade Works", "Intake in the north, recovery in the south", {"at": (490, 110)}),
        ("hidden", ("blob", oval(120, 790, 74, 46, 14, 0.05, 4)), "Service Vaults", "Underground, drawn apart", {"at": (120, 790)}),
        ("water", ("blob", [(560, 830), (700, 820), (840, 840), (830, 880), (600, 884)]), "", ""),
        ("river", [(490, 8), (490, 110), (478, 220), (470, 330)]),
        ("river", [(470, 330), (440, 400), (444, 480), (480, 540)]),
        ("river", [(470, 330), (535, 400), (536, 480), (500, 540)]),
        ("river", [(490, 540), (495, 640), (500, 730), (520, 830), (540, 892)]),
        ("bridge", [(446, 420), (410, 420)]), ("bridge", [(534, 420), (575, 420)]),
        ("bridge", [(450, 470), (420, 480)]), ("bridge", [(530, 470), (570, 490)]),
        ("rail", [(160, 360), (300, 430), (400, 450), (430, 560), (380, 700), (330, 780), (200, 880)], "curve"),
        ("rail", [(700, 230), (660, 380), (640, 500), (620, 690), (560, 760)], "curve"),
        ("rail", [(330, 320), (420, 330), (470, 335), (560, 345), (660, 380)], "curve"),
        ("edge", oval(470, 470, 380, 330, 30) + ["close"]),
        ("text", 490, 60, "the Northern Intake", 13),
        ("text", 720, 862, "Southern Recovery: the reed beds", 13),
        ("text", 500, 600, "the cascades", 13),
        ("text", 120, 852, "under the dotted line", 12),
        ("text", 70, 880, "to the western farmlands", 12),
        ("text", 852, 330, "Eastern", 12), ("text", 852, 346, "Burial Garden", 12),
    ],
}

CITIES["keth-veyra"] = {
    "title": "Keth Veyra",
    "sub": "District plan, north up. The dam crosses the river north to south",
    "ground": "green",
    "scale": (110, "500 m"),
    "keys": [("stream", "Spillways (104 in all)"), ("river", "The river"), ("road", "The Great Ramp and the valley roads"),
             ("wall", "The dam's crest")],
    "shapes": [
        ("water", ("poly", [(570, 0), (900, 0), (900, 900), (560, 900), (575, 720), (585, 450), (575, 180)]), "Reservoir Range", "Floating farms, breeding coves, the Work Harbour", {"at": (740, 300)}),
        ("farm", ("blob", [(20, 240), (160, 200), (330, 260), (372, 440), (340, 640), (180, 700), (20, 660)]), "The Mist Terraces", "Orchards, mills and farms below the dam", {"at": (150, 330)}),
        ("homes", ("poly", [(400, 140), (530, 150), (540, 450), (530, 750), (400, 760), (385, 450)]), "Wet Face", "Terraced streets between the spillways", {"at": (420, 300)}),
        ("hidden", ("poly", [(448, 190), (490, 192), (496, 450), (490, 706), (448, 708), (442, 450)]), "Deep Streets", "Galleries inside the dam", {"at": (469, 560), "alpha": 0.9}),
        ("industry", ("poly", [(496, 170), (532, 172), (540, 450), (532, 728), (496, 730), (500, 450)]), "Gateworks", "Capstans, counterweights, Gate Oxen", {"at": (518, 380), "alpha": 0.95}),
        ("military", ("poly", [(532, 150), (575, 180), (585, 450), (575, 690), (532, 700), (540, 450)]), "Rookery Crown", "The crest: three Brinewing towers", {"at": (560, 250)}),
        ("civic", ("blob", oval(552, 770, 52, 44, 12, 0.05, 2)), "Keepers' Rise", "The six halls; the Covenant Hall", {"at": (552, 770)}),
        ("poor", ("blob", [(320, 120), (400, 110), (402, 230), (350, 250), (310, 200)]), "Lowgate", "Rebuilt over the drowned ward", {"at": (352, 170)}),
        ("market", ("blob", oval(290, 790, 72, 46, 12, 0.06, 3)), "Dry Foot", "The inspected market for foreigners", {"at": (290, 790)}),
        ("green", ("blob", oval(700, 520, 34, 20, 8, 0.1, 1)), "", ""), ("green", ("blob", oval(780, 600, 40, 22, 8, 0.1, 2)), "", ""),
        ("green", ("blob", oval(690, 660, 30, 18, 8, 0.1, 3)), "", ""), ("green", ("blob", oval(800, 440, 30, 18, 8, 0.1, 4)), "", ""),
        ("stream", [(532, 230), (400, 236), (330, 300)]), ("stream", [(532, 330), (392, 336), (330, 380)]),
        ("stream", [(536, 560), (392, 556), (330, 520)]), ("stream", [(532, 650), (398, 650), (330, 590)]),
        ("river", [(538, 450), (390, 450), (300, 450), (160, 470), (8, 450)]),
        ("wall", [(552, 165), (562, 450), (552, 695)]),
        ("road", [(400, 700), (470, 600), (410, 500), (480, 400), (420, 300), (500, 220)], "curve"),
        ("road", [(8, 800), (220, 800), (340, 770), (400, 730)], "curve"),
        ("road", [(8, 560), (150, 580), (300, 560)], "curve"),
        ("text", 700, 560, "floating farms", 12), ("text", 740, 800, "the Six Coves", 12),
        ("text", 480, 124, "north gate", 12),
        ("text", 370, 728, "Halter Gate", 12),
        ("text", 190, 430, "the Mill Stairs", 12),
        ("text", 760, 120, "to the Far Boom", 12),
        ("text", 100, 760, "to the valley and the Bell Road", 12),
    ],
}


CITIES["vantress"] = {
    "title": "Vantress",
    "sub": "District plan at slack water, north (upstream) up",
    "ground": "water",
    "scale": (120, "250 m"),
    "keys": [("road", "The four bridge routes"), ("bridge", "Rope bridges between wards"),
             ("chain", "Winch chains"), ("edge", "Boat channels")],
    "shapes": [
        ("rich", ("blob", oval(450, 165, 175, 88, 16, 0.06, 4)), "Argent Heights", "Post houses, Grand Hotel, Maison Verrel", {"at": (450, 150)}),
        ("craft", ("blob", oval(708, 232, 98, 80, 14, 0.07, 6)), "Rainworks", "Cisterns where rain is tested and rationed", {"at": (708, 232)}),
        ("magic", ("blob", oval(752, 450, 92, 96, 14, 0.07, 8)), "Fossil Reach", "Divers, the Exchange, the glow tanks", {"at": (752, 450)}),
        ("market", ("rect", 372, 372, 156, 156), "Knot Square", "Market, bank, Hall of Seals; never moved", {"at": (450, 420)}),
        ("homes", ("blob", oval(196, 420, 128, 132, 16, 0.06, 10)), "Lantern Ward", "Bridgebacks, casino, theatre, Night Market", {"at": (196, 420)}),
        ("industry", ("blob", [(120, 640), (250, 596), (400, 606), (530, 640), (566, 730), (500, 812), (330, 842), (170, 812), (104, 730)]), "Lowwater Chainyards", "Raftworks, docks, Great Winch House, prison", {"at": (300, 700)}),
        ("farm", ("blob", oval(716, 692, 118, 92, 14, 0.07, 12)), "Reedwalk Yards", "Eel pens, gardens, tanneries", {"at": (716, 692)}),
        ("hidden", ("poly", [(372, 450), (528, 450), (540, 560), (500, 660), (420, 720), (330, 700), (318, 630), (372, 560)]), "Ward Null", "Underdecks: the erased ward", {"at": (440, 640), "alpha": 0.85}),
        ("night", ("blob", oval(104, 430, 40, 64, 10, 0.08, 3)), "", ""),
        ("road", [(450, 372), (450, 252)]),
        ("road", [(372, 450), (322, 440)]),
        ("road", [(528, 450), (600, 450), (660, 450)]),
        ("road", [(600, 450), (640, 290)]),
        ("road", [(600, 450), (646, 628)]),
        ("road", [(450, 528), (446, 612)]),
        ("bridge", [(300, 215), (262, 312)]), ("bridge", [(598, 196), (628, 208)]),
        ("bridge", [(728, 310), (738, 356)]), ("bridge", [(744, 544), (734, 602)]),
        ("bridge", [(566, 716), (602, 708)]), ("bridge", [(204, 550), (214, 606)]),
        ("chain", [(300, 760), (150, 520)]), ("chain", [(330, 770), (640, 740)]),
        ("edge", [(30, 130), (240, 262), (346, 340), (348, 560), (240, 574), (30, 610)], "curve"),
        ("edge", [(880, 332), (650, 334), (588, 400), (584, 600), (582, 700), (592, 880)], "curve"),
        ("text", 120, 205, "main channel", 11), ("text", 840, 318, "east channel", 11),
        ("text", 484, 318, "Brasswalk", 12), ("text", 330, 468, "Lantern Run", 12),
        ("text", 590, 436, "Greenline", 12), ("text", 492, 578, "Lowchain", 12),
        ("text", 104, 434, "Night Market", 11), ("text", 170, 318, "Red Pagoda", 11),
        ("text", 262, 380, "Seven Lanterns", 11), ("text", 450, 500, "Concourse of Laurels", 11),
        ("text", 450, 222, "Council House", 11), ("text", 310, 800, "Great Winch House", 11),
        ("text", 190, 690, "Raftworks", 11), ("text", 470, 786, "Dockside Prison", 11),
        ("text", 800, 400, "Deep Pit", 11), ("text", 450, 40, "upstream: five rivers", 12),
        ("text", 450, 880, "downstream, to the sea", 12),
    ],
}


def _arena_shapes():
    c = (450, 450)
    sh = [
        ("rock", ("disc", 450, 450, 436), "The High Rim", "Ninth Ring: Rimwalk, Far Seats, Wind Gardens", {"at": pol(450, 450, 414, 322)}),
        ("port", ("sector", 450, 450, 196, 390, 168, 192), "Southgate", "Great South Gate, Ember Stair, Bell Office", {"at": pol(450, 450, 340, 175)}),
        ("market", ("sector", 450, 450, 196, 390, 192, 258), "The Merchant Quarter", "Deep Sheds, appraisers, the Night Tables", {"at": pol(450, 450, 300, 225)}),
        ("night", ("sector", 450, 450, 196, 390, 258, 325), "The Dining Terraces", "Restaurants over the arena", {"at": pol(450, 450, 300, 291)}),
        ("rich", ("sector", 450, 450, 196, 390, 325, 35), "The Hotel Terraces", "Hotels and bidding balconies", {"at": pol(450, 450, 300, 348)}),
        ("homes", ("sector", 450, 450, 300, 390, 35, 125), "The Home Tiers", "Balcony houses, schools, the Morning Market", {"at": pol(450, 450, 346, 80)}),
        ("craft", ("sector", 450, 450, 196, 300, 35, 125), "The Artisan Courts", "Workshop courts in the old tunnels", {"at": pol(450, 450, 250, 80)}),
        ("military", ("sector", 450, 450, 196, 390, 125, 168), "The Fighters' Quarter", "Nine Yards, Hiring Hall, Weigh House", {"at": pol(450, 450, 300, 146)}),
        ("water", ("sector", 450, 450, 168, 196, 0, 359.9), "The Canal Quay", "First Ring: the Ring Canal and its quays", {"at": pol(450, 450, 182, 45)}),
        ("void", ("disc", 450, 450, 160), "The Floor", "Market by day, arena by night", {"at": (402, 328)}),
        ("water", ("sector", 450, 450, 30, 40, 0, 359.9), "", ""),
        ("civic", ("disc", 450, 450, 26), "", ""),
        ("hidden", ("blob", oval(84, 816, 58, 40, 14, 0.05, 5)), "The Underfloor", "Vaults, the Undercroft, cisterns; drawn apart", {"at": (84, 816)}),
        ("water", ("rect", 404, 852, 92, 40), "", ""),
    ]
    for a, nm in ((315, "Relics"), (45, "Alchemy"), (135, "Machinery"), (225, "Creatures")):
        x, y = pol(450, 450, 96, a)
        sh.append(("market", ("disc", x, y, 24), "", ""))
        sh.append(("bridge", [pol(450, 450, 40, a), pol(450, 450, 72, a)]))
        sh.append(("text", x, y + 4, nm, 10))
    for a in (0, 90, 180, 270):
        sh.append(("stream", [pol(450, 450, 196, a), pol(450, 450, 40, a)]))
        sh.append(("road", [pol(450, 450, 196, a), pol(450, 450, 436, a)]))
    for a in (45, 135, 225, 315):
        sh.append(("lane", [pol(450, 450, 196, a), pol(450, 450, 436, a)]))
    sh += [
        ("ring", 450, 450, 163, "wall"),
        ("stream", [(464, 646), (464, 852)]),
        ("text", 450, 454, "Exchange", 10),
        ("text", 450, 626, "Ember Gate", 11), ("text", 284, 450, "Salt Gate", 11),
        ("text", 450, 280, "Verdigris Gate", 11), ("text", 620, 450, "Ink Gate", 11),
        ("text", 450, 876, "Wet Yard", 11), ("text", 560, 880, "Caravan Fields", 11),
        ("text", 330, 880, "the Black Track", 11),
        ("text", 760, 80, "the Black Steppe", 12),
    ]
    return sh


CITIES["arena-city"] = {
    "title": "Arena City",
    "sub": "District plan, north up. Nine rings round the Floor",
    "ground": "sand",
    "scale": (116, "150 m"),
    "keys": [("wall", "The Ward Wall and its four gates"), ("stream", "Channels and the South Lock"),
             ("road", "The four gate stairs"), ("lane", "The four diagonal stairs"),
             ("bridge", "Bridges to the Four Platforms")],
    "scale_at": (40, 56),
    "shapes": _arena_shapes(),
}


def _oruvai_shapes():
    cx, cy, ri = 455, 445, 352
    outer, inner = [], []
    a = 292
    while a <= 292 + 316:
        t = 30 + 52 * max(0.0, math.cos(math.radians(a - 180)))
        outer.append(pol(cx, cy, ri + t, a))
        inner.append(pol(cx, cy, ri, a))
        a += 8
    band = outer + inner[::-1]
    return [
        ("holy", ("poly", band), "Bloomward", "Ivory blooms and rust-red pods on every approach", {"at": pol(cx, cy, ri + 42, 180)}),
        ("market", ("blob", oval(292, 628, 100, 72, 14, 0.07, 3)), "Giving Orchard", "Welcome Bower, displaying branches, Guest Hollows", {"at": (292, 628)}),
        ("farm", ("blob", oval(300, 278, 125, 95, 16, 0.07, 5)), "Sunmeadow Terraces", "Marrowfruit groves, grazing meadows, Winter Hollows", {"at": (300, 278)}),
        ("water", ("blob", oval(455, 450, 122, 78, 16, 0.05, 7)), "Stillwater Memory", "The lake, three islands, the Listening Bowers", {"at": (455, 492)}),
        ("craft", ("blob", oval(690, 462, 95, 125, 16, 0.07, 9)), "Weavers' Crown", "Tall woods: White Galleries, Loom Trees", {"at": (690, 462)}),
        ("homes", ("blob", oval(600, 256, 100, 80, 14, 0.07, 11)), "Great Nursery", "Spring pools, burrows, hanging nests", {"at": (600, 256)}),
        ("void", ("blob", oval(120, 448, 44, 132, 14, 0.08, 13)), "Quiet Verge", "The western ridge, cut off from the vines", {"at": (120, 448)}),
        ("port", ("blob", oval(490, 700, 140, 68, 16, 0.07, 15)), "Returning Gardens", "Reed beds, settling pools, the Last Orchard", {"at": (490, 700)}),
        ("green", ("blob", oval(400, 432, 24, 8, 8, 0.1, 1)), "", ""),
        ("green", ("blob", oval(452, 446, 26, 8, 8, 0.1, 2)), "", ""),
        ("green", ("blob", oval(506, 458, 24, 8, 8, 0.1, 3)), "", ""),
        ("stream", [(640, 200), (590, 300), (530, 400)], "curve"),
        ("stream", [(630, 210), (470, 200), (330, 250)], "curve"),
        ("stream", [(470, 526), (490, 640), (500, 760), (505, 885)], "curve"),
        ("road", [(150, 800), (240, 690), (292, 628), (250, 460), (300, 300), (430, 230), (560, 250)], "curve"),
        ("road", [(292, 628), (350, 540), (380, 500)], "curve"),
        ("lane", [(575, 455), (640, 460)]),
        ("lane", [(455, 530), (476, 650)]),
        ("lane", [(165, 448), (250, 460)]),
        ("edge", [(170, 320), (176, 448), (170, 576)], "curve"),
        ("text", 300, 612, "Welcome Bower", 11), ("text", 452, 424, "Listening Bowers", 11),
        ("text", 690, 430, "White Galleries", 11), ("text", 600, 232, "Patient Willow", 11),
        ("text", 660, 186, "Spring Head", 11), ("text", 490, 676, "Last Orchard", 11),
        ("text", 300, 250, "Winter Hollows", 11), ("text", 222, 384, "the Severed Line", 10),
        ("text", 110, 830, "to the Root Road", 12), ("text", 790, 60, "the Mirewood", 12),
        ("text", 560, 870, "to the Lantern Fen", 11),
    ]


CITIES["oruvai"] = {
    "title": "Oruvai",
    "sub": "District plan of the valley, north up",
    "ground": "green",
    "scale": (120, "400 m"),
    "keys": [("road", "The Herd Road and the lakeside avenue"), ("lane", "Paths and vineways"),
             ("stream", "The spring, the Braid and the outflow"), ("edge", "The Severed Line")],
    "shapes": _oruvai_shapes(),
}


def _basin_shapes():
    cx, cy, rim = 450, 452, 345

    def arc(r, a0, a1, step=4):
        pts, a = [], a0
        while a <= a1:
            pts.append(pol(cx, cy, r, a))
            a += step
        return pts

    shapes = [
        ("rock", ("blob", oval(56, 420, 26, 96, 12, 0.1, 4)), "", ""),
        ("sand", ("sector", cx, cy, 168, rim, 40, 140), "Windward Steps", "Forty dry terraces, sail baffles, colony plots", {"at": pol(cx, cy, 262, 72)}),
        ("farm", ("blob", oval(492, 520, 100, 70, 16, 0.05, 6)), "", ""),
        ("green", ("sector", cx, cy, 150, rim, 140, 205), "Cradle Courts", "Shaded nurseries, the Brood Registry", {"at": pol(cx, cy, 262, 180)}),
        ("craft", ("sector", cx, cy, 172, rim, 205, 250), "Whitekiln", "Glass studios, the Long Furnace, the Glass Walk", {"at": pol(cx, cy, 300, 240)}),
        ("industry", ("sector", cx, cy, 236, rim, 250, 300), "Assay Yards", "Crushing sheds, Furnace Row, the House of Measures", {"at": pol(cx, cy, 290, 293)}),
        ("market", ("sector", cx, cy, 186, rim, 300, 345), "Weighmarket", "Caravan courts, the Great Scales, the Exchange Steps", {"at": pol(cx, cy, 235, 332)}),
        ("rich", ("sector", cx, cy, 236, rim, 345, 400), "High Terraces", "Merchants' houses, guesthouses, walled gardens", {"at": pol(cx, cy, 262, 22)}),
        ("water", ("blob", oval(418, 372, 128, 104, 18, 0.05, 8)), "Cistern Ward", "Covered reservoirs, the Well Court, the Great Baths", {"at": (372, 414)}),
        ("ring", cx, cy, 378, "edge"),
        ("ring", cx, cy, rim - 9, "lane"),
        # the windcatcher walls, three lines on the eastern rim
        ("wall", arc(rim + 12, 48, 72, 2)), ("wall", arc(rim + 12, 78, 102, 2)), ("wall", arc(rim + 12, 108, 132, 2)),
        # the Glass Road, in by the cut in the north-west rim
        ("road", [(40, 150), (120, 190), pol(cx, cy, rim, 318), pol(cx, cy, 240, 318)], "curve"),
        ("lane", [pol(cx, cy, 240, 318), pol(cx, cy, 262, 340), pol(cx, cy, 300, 358), pol(cx, cy, 320, 12)], "curve"),
        ("road", [pol(cx, cy, 240, 318), (350, 330), (418, 352)], "curve"),
        # the Blue Channel, from the First Well down to the basin floor
        ("stream", [(418, 352), (450, 420), (476, 478)], "curve"),
        # the Basket Ramps down the Steps, and the cart line across the floor to the Yards
        ("rail", [pol(cx, cy, rim - 9, 58), pol(cx, cy, 175, 70)]),
        ("rail", [pol(cx, cy, rim - 9, 82), pol(cx, cy, 150, 88)]),
        ("rail", [pol(cx, cy, rim - 9, 104), pol(cx, cy, 150, 104)]),
        ("rail", [pol(cx, cy, rim - 9, 126), pol(cx, cy, 165, 120)]),
        ("rail", [(560, 540), (450, 566), (330, 540), pol(cx, cy, 240, 256)], "curve"),
        ("bridge", [pol(cx, cy, 240, 256), pol(cx, cy, 292, 262)]),
        ("lane", [pol(cx, cy, 176, 228), pol(cx, cy, rim - 9, 228)]),
        ("lane", [(430, 470), (445, 600), pol(cx, cy, 250, 172)], "curve"),
        ("text", 418, 344, "Well Court", 11), ("text", 470, 388, "Great Baths", 11),
        ("text", 500, 524, "Great Colony Fields", 12),
        ("text", 300, 300, "Great Scales", 11), ("text", 196, 190, "Glass Gate", 11),
        ("text", 392, 164, "Exchange Steps", 11), ("text", 480, 132, "Guest Terrace", 11),
        ("text", 168, 392, "House of Measures", 11), ("text", 190, 470, "Furnace Row", 11),
        ("text", 214, 522, "Tally Bridge", 10), ("text", 56, 424, "Slag Fans", 10),
        ("text", 232, 676, "Long Furnace", 11), ("text", 300, 622, "Glass Walk", 10),
        ("text", 480, 742, "Brood Registry", 11), ("text", 560, 690, "Old Mounds", 11),
        ("text", 690, 452, "Sailhouse", 11), ("text", 640, 400, "Sifters' Shrine", 10),
        ("text", 742, 300, "Red Ground", 10), ("text", 690, 340, "Green Ground", 10),
        ("text", 640, 500, "Pale Ground", 10), ("text", 668, 648, "Salt Ground", 10),
        ("text", 716, 560, "Bright Ground", 10),
        ("text", 842, 440, "wind from", 11), ("text", 842, 454, "the Rustfall", 11), ("text", 842, 468, "Range", 11),
        ("text", 96, 132, "the Glass Road", 12), ("text", 450, 878, "the Catch Ring", 11),
    ]
    return shapes


CITIES["sifting-basin"] = {
    "title": "The Sifting Basin",
    "sub": "District plan of the hollow, north up",
    "ground": "sand",
    "scale": (115, "400 m"),
    "compass": (850, 90),
    "keys": [("wall", "The windcatcher walls"), ("road", "The Glass Road"), ("lane", "The rim road, stairs and lanes"),
             ("rail", "The Basket Ramps and the cart line"), ("stream", "The Blue Channel"), ("edge", "The Catch Ring")],
    "shapes": _basin_shapes(),
}


def main():
    want = sys.argv[1:]
    for key, city in CITIES.items():
        if want and key not in want:
            continue
        print(render(key, city))


if __name__ == "__main__":
    main()
