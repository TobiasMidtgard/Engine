#!/usr/bin/env python3
"""Draws the spells' own pictures for the bar and the Spells page, in the gilt manner of the
UI's spell glyphs (crates/ui/assets/make_gilt.py): solid gold shapes on a 64 box, lighter at
the top, with dark cut-outs. Run it from anywhere; it writes the .svg files beside itself.

    python3 games/rpg/src/magic/icons/make_icons.py

Only the pictures listed in PICTURES are written; the older ones in this folder (flame jet,
frost wall, soothe, breeze, warmth, firefly, daybreak) were drawn by hand and are left alone.
Edit this script, not the files it writes. `bar.rs` lists every picture in its `PICTURES`.
"""

import math
import os

HERE = os.path.dirname(os.path.abspath(__file__))

GOLD = (
    '<linearGradient id="g" gradientUnits="userSpaceOnUse" x1="0" y1="0" x2="0" y2="64">'
    '<stop offset="0" stop-color="#fff0c8"/><stop offset="0.45" stop-color="#ecd29a"/>'
    '<stop offset="1" stop-color="#c29d5e"/></linearGradient>'
)
# What a "K" (a cut into the gold) and an "E" (a dark edge that parts two gold shapes) become.
INK = '"#1a1408" stroke-opacity="0.62" fill-opacity="0.62"'
EDGE = '"#120d05"'


def svg(body):
    body = body.replace('"G"', '"url(#g)"').replace('"K"', INK).replace('"E"', EDGE)
    return (
        '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 64 64">\n'
        f"<defs>\n{GOLD}\n</defs>\n{body}\n</svg>\n"
    )


def n(v):
    return f"{v:.2f}".rstrip("0").rstrip(".")


def ell(cx, cy, rx, ry):
    """An ellipse as a closed path."""
    return (
        f"M{n(cx - rx)} {n(cy)} A{n(rx)} {n(ry)} 0 1 0 {n(cx + rx)} {n(cy)} "
        f"A{n(rx)} {n(ry)} 0 1 0 {n(cx - rx)} {n(cy)} Z"
    )


def ring(cx, cy, rx, ry, t):
    """An oval ring `t` thick (fill it evenodd)."""
    return ell(cx, cy, rx, ry) + " " + ell(cx, cy, rx - t, ry - t)


def spiral(cx, cy, r0, grow, turns, steps=90):
    pts = []
    for i in range(steps + 1):
        a = turns * math.tau * i / steps
        r = r0 + grow * a
        pts.append((cx + r * math.cos(a), cy + r * math.sin(a)))
    return "M" + " L".join(f"{n(x)} {n(y)}" for x, y in pts)


def rays(cx, cy, r0, r1, count, turn=0.0):
    """`count` strokes round a centre, from `r0` out to `r1`; `turn` in steps of a ray."""
    out = []
    for i in range(count):
        a = math.tau * (i + turn) / count
        c, s = math.cos(a), math.sin(a)
        out.append(f"M{n(cx + r0 * c)} {n(cy + r0 * s)} L{n(cx + r1 * c)} {n(cy + r1 * s)}")
    return " ".join(out)


def flake(cx, cy, r, barbs=True):
    """A snowflake: three strokes through a centre, with a barb on each arm."""
    out = []
    for i in range(6):
        a = math.tau * i / 6 + math.pi / 2
        c, s = math.cos(a), math.sin(a)
        if i < 3:
            out.append(f"M{n(cx - r * c)} {n(cy - r * s)} L{n(cx + r * c)} {n(cy + r * s)}")
        if barbs:
            bx, by = cx + 0.58 * r * c, cy + 0.58 * r * s
            for side in (-1, 1):
                b = a + side * math.radians(52)
                out.append(
                    f"M{n(bx)} {n(by)} L{n(bx + 0.34 * r * math.cos(b))} "
                    f"{n(by + 0.34 * r * math.sin(b))}"
                )
    return " ".join(out)



def turned(points, cx=32.0, cy=32.0, deg=45.0):
    """Points of a shape drawn upright about (0, 0), turned clockwise and moved to a centre."""
    a = math.radians(deg)
    c, s = math.cos(a), math.sin(a)
    return [(cx + x * c - y * s, cy + x * s + y * c) for x, y in points]


def poly(points):
    return "M" + " L".join(f"{n(x)} {n(y)}" for x, y in points) + " Z"


def sword():
    """A sword from the lower left to the upper right: blade, guard, grip and pommel, with a
    dark fuller down the blade."""
    blade = turned([(0, -31), (3.6, -24.6), (3.6, 9), (-3.6, 9), (-3.6, -24.6)])
    guard = turned([(-10.6, 9), (10.6, 9), (10.6, 13), (-10.6, 13)])
    grip = turned([(-2.3, 13), (2.3, 13), (2.3, 23.4), (-2.3, 23.4)])
    (px, py), = turned([(0, 26.6)])
    fuller = turned([(0, -21), (0, 5)])
    return (
        f'<path d="{poly(blade)} {poly(guard)} {poly(grip)} {ell(px, py, 3.5, 3.5)}" fill="G"/>'
        f'<path d="M{n(fuller[0][0])} {n(fuller[0][1])} L{n(fuller[1][0])} {n(fuller[1][1])}" '
        'fill="none" stroke="K" stroke-width="1.8" stroke-linecap="round"/>'
    )


def tongue(cx, cy, s, lean=0.0):
    """A tongue of flame, its point up, `s` high from its middle; `lean` tips the point."""
    t = cx + lean * s
    return (
        f"M{n(t)} {n(cy - s)} C{n(cx + 0.62 * s)} {n(cy - 0.3 * s)} {n(cx + 0.56 * s)} "
        f"{n(cy + 0.52 * s)} {n(cx)} {n(cy + 0.62 * s)} C{n(cx - 0.56 * s)} {n(cy + 0.52 * s)} "
        f"{n(cx - 0.62 * s)} {n(cy - 0.3 * s)} {n(t)} {n(cy - s)} Z"
    )


def star4(cx, cy, r, waist=0.26):
    """A four-pointed star (a glint)."""
    w = r * waist
    pts = [
        (cx, cy - r), (cx + w, cy - w), (cx + r, cy), (cx + w, cy + w),
        (cx, cy + r), (cx - w, cy + w), (cx - r, cy), (cx - w, cy - w),
    ]
    return poly(pts)


def bust(cx, top):
    """A head and shoulders, the head's crown at `top`."""
    return (
        ell(cx, top + 9, 8.6, 9)
        + f" M{n(cx - 17)} {n(top + 50)} C{n(cx - 17)} {n(top + 33)} {n(cx - 10)} {n(top + 23)} "
        f"{n(cx)} {n(top + 23)} C{n(cx + 10)} {n(top + 23)} {n(cx + 17)} {n(top + 33)} "
        f"{n(cx + 17)} {n(top + 50)} Z"
    )


SHIELD = "M32 4 L54.4 11.4 V30 C54.4 44.4 45.4 54.4 32 60.4 C18.6 54.4 9.6 44.4 9.6 30 V11.4 Z"
CLOUD = (
    "M14 30 C8 30 4 26 4 21 C4 16 8 12.4 13 12.4 C14.6 7 19.6 3 26 3 C32 3 37 6.4 39.4 11.4 "
    "C41 10.6 42.8 10.2 44.6 10.2 C52 10.2 58 15 58 21 C58 26 54 30 48 30 Z"
)

def arc(cx, cy, rx, ry, a0, a1, steps=28):
    """Part of an oval as an open stroke, from `a0` to `a1` degrees (0 is right, 90 is down)."""
    pts = []
    for i in range(steps + 1):
        a = math.radians(a0 + (a1 - a0) * i / steps)
        pts.append((cx + rx * math.cos(a), cy + ry * math.sin(a)))
    return "M" + " L".join(f"{n(x)} {n(y)}" for x, y in pts)


def wave(x, top, bottom, sway):
    """An upright stroke that sways twice on its way down."""
    mid = (top + bottom) / 2
    q = (bottom - top) / 4
    return (
        f"M{n(x)} {n(top)} C{n(x - sway)} {n(top + q)} {n(x + sway)} {n(mid - q * 0.4)} "
        f"{n(x)} {n(mid)} C{n(x - sway)} {n(mid + q * 0.4)} {n(x + sway)} {n(bottom - q)} "
        f"{n(x)} {n(bottom)}"
    )


PICTURES = {
    # Flame blade: a sword with fire along it.
    "flame_blade": (
        sword()
        + f'<path d="{tongue(21, 27, 8.4, -0.2)} {tongue(31.4, 16.4, 9.6, -0.16)} '
        f'{tongue(42.4, 8.6, 6.6, -0.2)}" fill="G"/>'
        f'<path d="{tongue(31.4, 19, 4.2, -0.1)}" fill="K"/>'
        f'<path d="{ell(11, 15, 1.8, 1.8)} {ell(21, 6.4, 1.5, 1.5)}" fill="G"/>'
    ),
    # Frost blade: a sword with rime on it.
    "frost_blade": (
        sword()
        + f'<path d="{flake(19, 19, 12.4)}" fill="none" stroke="G" stroke-width="2.8" '
        'stroke-linecap="round"/>'
        '<path d="M50 40 L56.6 52 L47 47.6 Z M39 50 L42.6 60 L35 55.4 Z" fill="G"/>'
    ),
    # Storm blade: a sword with lightning running off it.
    "storm_blade": (
        sword()
        + '<path d="M25.6 3 L10 22.6 H19.6 L14 38 L33 16.6 H23.6 L30 3 Z" fill="G"/>'
        '<path d="M24 7.6 L15.6 19.6 H22" fill="none" stroke="K" stroke-width="1.5" '
        'stroke-linecap="round" stroke-linejoin="round"/>'
        '<path d="M46 42 L52 46 L49 51 L57 56 M38 52 L42 58" fill="none" stroke="G" '
        'stroke-width="2.6" stroke-linecap="round" stroke-linejoin="round"/>'
    ),
    # Frozen road: plates of ice running out over the water, away from you.
    "frozen_road": (
        f'<path d="{poly([(13, 61), (51, 61), (45, 46), (19, 46)])} '
        f'{poly([(21, 42.6), (43, 42.6), (39, 31.6), (25, 31.6)])} '
        f'{poly([(26.4, 28.4), (37.6, 28.4), (35.2, 20.6), (28.8, 20.6)])}" fill="G"/>'
        '<path d="M21 56 L29 51 L33 55 M37 57 L43 51.6 M27 39 L33 35.6 L37 38.6" fill="none" '
        'stroke="K" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round"/>'
        '<path d="M2 54 C5 51.6 8 56.4 11 54 M53 54 C56 51.6 59 56.4 62 54 M7 39 C10 36.6 13 41.4 '
        '16 39 M48 39 C51 36.6 54 41.4 57 39 M14 26 C16.4 24 18.8 28 21.2 26 M42.8 26 C45.2 24 '
        '47.6 28 50 26" fill="none" stroke="G" stroke-width="2.4" stroke-linecap="round"/>'
        f'<path d="{flake(32, 9, 7, False)}" fill="none" stroke="G" stroke-width="2.4" '
        'stroke-linecap="round"/>'
    ),
    # Ice floe: a slab of ice afloat, and what it was thrown as.
    "ice_floe": (
        f'<path d="{poly([(6, 38), (18, 29), (42, 27), (58, 34), (52, 44.6), (30, 48), (12, 45)])}" '
        'fill="G"/>'
        '<path d="M17 37 L28 33.6 L35 39.6 L46 35" fill="none" stroke="K" stroke-width="1.7" '
        'stroke-linecap="round" stroke-linejoin="round"/>'
        f'<path d="{poly([(16, 49.4), (30, 52), (48, 48.6), (39, 55.6), (25, 56.4)])}" fill="G"/>'
        '<path d="M2 51 C4.6 49 7.2 53 9.8 51 M54.2 51 C56.8 49 59.4 53 62 51 M10 61 C13 58.6 16 '
        '63.4 19 61 C22 58.6 25 63.4 28 61 C31 58.6 34 63.4 37 61 C40 58.6 43 63.4 46 61 C49 58.6 '
        '52 63.4 55 61" fill="none" stroke="G" stroke-width="2.4" stroke-linecap="round"/>'
        f'<path d="{flake(32, 12.6, 9.6)}" fill="none" stroke="G" stroke-width="2.6" '
        'stroke-linecap="round"/>'
    ),
    # Frost step: a boot coming down on water, and the ice that meets it.
    "frost_step": (
        f'<path d="{poly([(22, 4), (36, 4), (36, 27), (50, 32.6), (53, 41), (22, 41)])}" fill="G"/>'
        '<path d="M22 12 H36 M36 27 L30 31" fill="none" stroke="K" stroke-width="1.8" '
        'stroke-linecap="round"/>'
        f'<path d="{poly([(6, 45), (58, 45), (51, 55.6), (13, 55.6)])}" fill="G"/>'
        '<path d="M16 49 L25 52 M33 48.6 L40 52.6 L47 49" fill="none" stroke="K" stroke-width="1.6" '
        'stroke-linecap="round" stroke-linejoin="round"/>'
        '<path d="M4 61 C7 58.6 10 63.4 13 61 M51 61 C54 58.6 57 63.4 60 61" fill="none" '
        'stroke="G" stroke-width="2.4" stroke-linecap="round"/>'
        f'<path d="{flake(10, 22, 6.6, False)} {flake(52, 14, 5, False)}" fill="none" stroke="G" '
        'stroke-width="2.2" stroke-linecap="round"/>'
    ),
    # Quicken: an arrowhead with the wind behind it.
    "quicken": (
        '<path d="M35 9 L61 32 L35 55 L40.6 39.6 H24 L28 24.4 H40.6 Z" fill="G"/>'
        '<path d="M44 24.6 L52.4 32 L44 39.4" fill="none" stroke="K" stroke-width="2.2" '
        'stroke-linejoin="round" stroke-linecap="round"/>'
        '<path d="M7 21.6 H22 M3 32 H19 M7 42.4 H22" fill="none" stroke="G" stroke-width="3.4" '
        'stroke-linecap="round"/>'
    ),
    # Bark skin: a shield of bark, its grain and a knot.
    "bark_skin": (
        f'<path d="{SHIELD}" fill="G"/>'
        '<path d="M21.6 13.6 C19 23 25 30 21.6 41.6 M42.4 13.6 C45 23 39 30 42.4 41.6 '
        'M32 9.6 V20.6 M32 39.4 C33.6 44 30.6 49 32 55" fill="none" stroke="K" '
        'stroke-width="2" stroke-linecap="round"/>'
        f'<path d="{ring(32, 30, 5.4, 7.6, 2)}" fill="K" fill-rule="evenodd"/>'
        f'<path d="{ell(32, 30, 1.5, 2.4)}" fill="K"/>'
    ),
    # Veil: an eye struck through.
    "veil": (
        '<path d="M3.6 32 C13.6 18 23.6 12.6 32 12.6 C40.4 12.6 50.4 18 60.4 32 C50.4 46 40.4 '
        "51.4 32 51.4 C23.6 51.4 13.6 46 3.6 32 Z M11.4 32 C18.6 41.4 25.4 45.4 32 45.4 C38.6 "
        '45.4 45.4 41.4 52.6 32 C45.4 22.6 38.6 18.6 32 18.6 C25.4 18.6 18.6 22.6 11.4 32 Z" '
        'fill="G" fill-rule="evenodd"/>'
        f'<path d="{ell(32, 32, 8.6, 8.6)}" fill="G"/>'
        '<path d="M11 57 L53 7" fill="none" stroke="E" stroke-width="10" stroke-linecap="round"/>'
        '<path d="M11 57 L53 7" fill="none" stroke="G" stroke-width="4" stroke-linecap="round"/>'
    ),
    # Lull: a sickle moon and sleep rising from it.
    "lull": (
        '<path d="M34 7 C17.5 9 7 21.5 7 36 C7 50 19.5 58.5 32 58.5 C40.5 58.5 47 54.5 51 48 '
        'C34.5 50.5 22 40 22 26 C22 18 26 11.5 34 7 Z" fill="G"/>'
        '<path d="M34 25 H47 L34 40 H47" fill="none" stroke="G" stroke-width="3.4" '
        'stroke-linejoin="round" stroke-linecap="round"/>'
        '<path d="M49 9 H58 L49 19 H58" fill="none" stroke="G" stroke-width="2.6" '
        'stroke-linejoin="round" stroke-linecap="round"/>'
    ),
    # Telekinesis: an open hand and a stone held over it by nothing.
    "telekinesis": (
        '<path d="M23 15 L31 5 L42 7.6 L46 17.6 L38.4 25 L26.6 24 Z" fill="G"/>'
        '<path d="M31 5 L33.4 16 L46 17.6 M33.4 16 L26.6 24" fill="none" stroke="K" '
        'stroke-width="1.6" stroke-linejoin="round"/>'
        '<path d="M25 31 Q34.6 26.6 44 31 M28.6 36.4 Q34.6 33.6 40.4 36.4" fill="none" '
        'stroke="G" stroke-width="2.2" stroke-linecap="round"/>'
        '<path d="M12 43 C16 39.6 22 39 28 41 L38.4 44.4 C41.6 45.4 41.2 49.6 37.6 49.6 L30 49.4 '
        "L44 51.4 L53.6 44.6 C56.6 42.6 59.8 46 57.4 48.8 L46.4 59 C44.4 60.6 42 61.4 39 61.4 "
        'H24 C19 61.4 15 59 12 56 Z" fill="G"/>'
        '<path d="M3 41 H10 V58.4 H3 Z" fill="G"/>'
    ),
    # Blood dart: a drop thrown point first, more of it behind.
    "blood_dart": (
        '<path d="M59 5 C52 20 48 33 38 42 C30 49.4 18 47.4 14.6 39 C11.4 30.6 16.6 21.4 '
        '27 17.4 C38 13.4 48 12 59 5 Z" fill="G"/>'
        '<path d="M24.4 25.4 C19.6 29 19 36 23.4 39.4 C28.6 41.4 33.6 37.6 35 32" fill="none" '
        'stroke="K" stroke-width="2.4" stroke-linecap="round"/>'
        f'<path d="{ell(11, 50.4, 3.6, 3.6)}" fill="G"/><path d="{ell(5.4, 58, 2.3, 2.3)}" fill="G"/>'
    ),
    # Blight: an eaten leaf and what drifts off it.
    "blight": (
        '<path d="M8 55 C5 34 16 13 50 6 C57 30 47 52 22 57 C17.6 57.8 12.6 57 8 55 Z" fill="G"/>'
        '<path d="M10.6 54 C21 41 34 26 48.6 9" fill="none" stroke="K" stroke-width="2" '
        'stroke-linecap="round"/>'
        '<path d="M20 43 L16.6 33 M28.6 33.6 L26 23 M37.6 23.4 L36 14.6 M23 40 L34 43.6 '
        'M32 30 L43 32" fill="none" stroke="K" stroke-width="1.4" stroke-linecap="round"/>'
        f'<path d="{ell(31, 43, 4.4, 4.4)}" fill="E"/><path d="{ell(42.4, 22.6, 3.4, 3.4)}" fill="E"/>'
        f'<path d="{ell(19.6, 27, 3, 3)}" fill="E"/>'
        f'<path d="{ell(53, 47, 3, 3)}" fill="G"/><path d="{ell(57.6, 57, 2.1, 2.1)}" fill="G"/>'
        f'<path d="{ell(45.6, 58, 1.8, 1.8)}" fill="G"/>'
    ),
    # Leech: a bitten heart, and what is drawn out of it.
    "leech": (
        '<path d="M29 53 C15 43 5 33.6 5 22.6 C5 14.6 11.4 9 18 9 C22.6 9 26.6 11.6 29 15.8 '
        'C31.4 11.6 35.4 9 40 9 C46.6 9 53 14.6 53 22.6 C53 33.6 43 43 29 53 Z" fill="G"/>'
        '<path d="M20.4 22 H26 L23.2 32.4 Z M32 22 H37.6 L34.8 32.4 Z" fill="K"/>'
        '<path d="M37 45.4 C45 44.6 45.6 54.4 52.4 54.4 C56.4 54.4 59 56.6 61 60" fill="none" '
        'stroke="G" stroke-width="3.4" stroke-linecap="round"/>'
        f'<path d="{ell(58, 45.6, 2.4, 2.4)}" fill="G"/>'
    ),
    # Bone spear: a bone ground to a point.
    "bone_spear": (
        '<path d="M14 50 L42 22" fill="none" stroke="G" stroke-width="5.6" stroke-linecap="round"/>'
        '<path d="M61 3 L51 31 L43.6 20.4 L33 13 Z" fill="G"/>'
        '<path d="M56.6 7.4 L45 19" fill="none" stroke="K" stroke-width="1.8" stroke-linecap="round"/>'
        f'<path d="{ell(9, 48.4, 5.4, 5.4)}" fill="G"/><path d="{ell(15.6, 55, 5.4, 5.4)}" fill="G"/>'
        '<path d="M22.6 38.4 L25.6 41.4 M29 32 L32 35" fill="none" stroke="K" stroke-width="1.6" '
        'stroke-linecap="round"/>'
    ),
    # Raise dead: a skull, and the ground giving it up.
    "raise_dead": (
        '<path d="M32 4 C45.6 4 54 13.6 54 25.6 C54 32.6 51 37.6 47 40.6 V47.6 C47 49.8 45.6 51 '
        '43.6 51 H20.4 C18.4 51 17 49.8 17 47.6 V40.6 C13 37.6 10 32.6 10 25.6 C10 13.6 18.4 4 '
        '32 4 Z" fill="G"/>'
        f'<path d="{ell(23, 26.6, 5.8, 6.6)}" fill="K"/><path d="{ell(41, 26.6, 5.8, 6.6)}" fill="K"/>'
        '<path d="M32 32.6 L35.2 40 H28.8 Z" fill="K"/>'
        '<path d="M26 44.6 V51 M32 44.6 V51 M38 44.6 V51" fill="none" stroke="K" '
        'stroke-width="1.8"/>'
        '<path d="M6 60 H24 L27.6 55.6 L32 60 L36.4 55.6 L40 60 H58" fill="none" stroke="G" '
        'stroke-width="2.8" stroke-linecap="round" stroke-linejoin="round"/>'
    ),
    # Fetter: a shackle and its chain.
    "fetter": (
        f'<path d="{ring(19.6, 31, 17, 17, 6)}" fill="G" fill-rule="evenodd"/>'
        '<path d="M15.6 10 H23.6 V18.6 H15.6 Z" fill="G"/>'
        f'<path d="{ell(19.6, 48, 1.9, 1.9)}" fill="K"/>'
        f'<path d="{ring(42.6, 31, 9.6, 7, 3.4)}" fill="G" fill-rule="evenodd"/>'
        '<path d="M48 31 H55" fill="none" stroke="G" stroke-width="5.2" stroke-linecap="round"/>'
        f'<path d="{ring(55.4, 31, 7.8, 7, 3.4)}" fill="G" fill-rule="evenodd"/>'
        '<path d="M52 44 L46 56 M58 43.6 L58.6 53" fill="none" stroke="G" stroke-width="2.4" '
        'stroke-linecap="round"/>'
    ),
    # Mire: the slow turn of a bog.
    "mire": (
        f'<path d="{spiral(32, 24, 1.0, 1.02, 2.6)}" fill="none" stroke="G" stroke-width="3.8" '
        'stroke-linecap="round" stroke-linejoin="round"/>'
        '<path d="M5 49.6 Q12 44.6 19 49.6 T33 49.6 T47 49.6 T59 48.6" fill="none" stroke="G" '
        'stroke-width="3.2" stroke-linecap="round"/>'
        '<path d="M11 58 Q18 53.6 25 58 T39 58 T53 58" fill="none" stroke="G" stroke-width="2.6" '
        'stroke-linecap="round"/>'
    ),
    # Dread: a face with nothing behind it.
    "dread": (
        '<path d="M32 4 C46.4 4 54.6 15.6 54.6 30 V59 L47.2 52.6 L39.6 59 L32 52.6 L24.4 59 '
        'L16.8 52.6 L9.4 59 V30 C9.4 15.6 17.6 4 32 4 Z" fill="G"/>'
        '<path d="M17.6 20.6 L29 25.6 C29.6 31.6 27.4 35.4 23.6 35.4 C19.6 35.4 17 30.6 17.6 20.6 Z '
        'M46.4 20.6 L35 25.6 C34.4 31.6 36.6 35.4 40.4 35.4 C44.4 35.4 47 30.6 46.4 20.6 Z" fill="K"/>'
        f'<path d="{ell(32, 44, 4.6, 5.8)}" fill="K"/>'
    ),
    # Goad: a bull with its head down.
    "goad": (
        '<path d="M23 25 C12 23 4.6 14.6 6 4 C9.6 11.6 16 15.6 26 17 Z M41 25 C52 23 59.4 14.6 '
        '58 4 C54.4 11.6 48 15.6 38 17 Z" fill="G"/>'
        '<path d="M19.6 18.6 H44.4 L49 30.6 L40.6 52 C37.6 58.6 26.4 58.6 23.4 52 L15 30.6 Z" '
        'fill="G"/>'
        '<path d="M21 28.6 L30 33 L29 36.4 L21.6 33.4 Z M43 28.6 L34 33 L35 36.4 L42.4 33.4 Z" '
        'fill="K"/>'
        f'<path d="{ell(28.4, 49, 1.7, 1.7)}" fill="K"/><path d="{ell(35.6, 49, 1.7, 1.7)}" fill="K"/>'
        '<path d="M26.6 56.6 C26.6 63 37.4 63 37.4 56.6" fill="none" stroke="G" stroke-width="2.2" '
        'stroke-linecap="round"/>'
    ),
    # Candle: a flame on its candle, in a dish with a ring to carry it by.
    "candle": (
        '<path d="M32 4 C36.4 10.6 39.6 14 39.6 19.4 C39.6 24 36.2 27 32 27 C27.8 27 24.4 24 '
        '24.4 19.4 C24.4 14 27.6 10.6 32 4 Z" fill="G"/>'
        '<path d="M32 14.6 C34 17.6 35.2 19.2 35.2 21.2 C35.2 23.2 33.8 24.6 32 24.6 C30.2 24.6 '
        '28.8 23.2 28.8 21.2 C28.8 19.2 30 17.6 32 14.6 Z" fill="K"/>'
        '<path d="M32 27 V31" fill="none" stroke="G" stroke-width="1.8"/>'
        '<path d="M24.6 31 H39.4 V51 H24.6 Z" fill="G"/>'
        '<path d="M29 31 V38.6 C29 41 32.4 41 32.4 38.6 V35.6" fill="none" stroke="K" '
        'stroke-width="1.6" stroke-linecap="round"/>'
        '<path d="M12 51 H50 C50 56.6 43.6 60 31 60 C18.4 60 12 56.6 12 51 Z" fill="G"/>'
        f'<path d="{ring(54.4, 52, 5, 5, 2.2)}" fill="G" fill-rule="evenodd"/>'
    ),
    # Spark: a ball of fire with its tongues behind it.
    "spark": (
        '<path d="M58 22 C58 31 51 38 42 38 C38 38 34.6 36.8 32 34.6 C26 40 17 44 4 46 C13 40 '
        "19 34 22.6 27.6 C16 28.6 10.6 31 5 35 C10.6 25 18 19.6 27 17.6 C29 10.6 35 6 42 6 "
        'C51 6 58 13 58 22 Z" fill="G"/>'
        f'<path d="{ell(42, 22, 7.6, 7.6)}" fill="K"/>'
        f'<path d="{ell(12, 55, 2.6, 2.6)}" fill="G"/><path d="{ell(22, 51, 1.8, 1.8)}" fill="G"/>'
    ),
    # Rime: three shards of ice, thrown.
    "rime": (
        '<path d="M60 4 L44 38 L30 44 L36 30 Z" fill="G"/>'
        '<path d="M57 8 L38.6 36.6" fill="none" stroke="K" stroke-width="1.8" stroke-linecap="round"/>'
        '<path d="M34 6 L27 28 L18 33 L21.6 22 Z M58 34 L47.6 52 L38 56 L42.4 46 Z" fill="G"/>'
        '<path d="M24 46 L8 60 L12 50 Z" fill="G"/>'
        '<path d="M14 40 l1.3 3.2 3.2 1.3 -3.2 1.3 -1.3 3.2 -1.3 -3.2 -3.2 -1.3 3.2 -1.3 Z" fill="G"/>'
    ),
    # Jolt: one stroke of lightning.
    "jolt": (
        '<path d="M40 2 L13 36 H28.6 L21 62 L51 25.6 H35.4 L46 2 Z" fill="G"/>'
        '<path d="M37.6 8 L22 31.6 H33" fill="none" stroke="K" stroke-width="1.8" '
        'stroke-linecap="round" stroke-linejoin="round"/>'
        '<path d="M6 14 L11 18 M4 26 H10 M54 44 L59 48 M52 54 H58" fill="none" stroke="G" '
        'stroke-width="2.4" stroke-linecap="round"/>'
    ),
    # Chain lightning: the stroke leaping from one to the next.
    "chain_lightning": (
        '<path d="M11 47 L17 33 L23 37 L29 20 M36 17.6 L42 26 L39 31 L50 40" fill="none" '
        'stroke="G" stroke-width="3.4" stroke-linecap="round" stroke-linejoin="round"/>'
        f'<path d="{ell(9.6, 51, 6.6, 6.6)}" fill="G"/><path d="{ell(32, 13.6, 7.4, 7.4)}" fill="G"/>'
        f'<path d="{ell(54, 45, 6.6, 6.6)}" fill="G"/>'
        f'<path d="{ell(9.6, 51, 2.4, 2.4)}" fill="K"/><path d="{ell(32, 13.6, 2.8, 2.8)}" fill="K"/>'
        f'<path d="{ell(54, 45, 2.4, 2.4)}" fill="K"/>'
        '<path d="M22 56 L30 52 L34 57 L44 54" fill="none" stroke="G" stroke-width="2" '
        'stroke-linecap="round" stroke-linejoin="round"/>'
    ),
    # Mend: a wound stitched shut, the needle still in the thread.
    "mend": (
        '<path d="M32 5 C40.4 18 50.4 28 50.4 40.4 C50.4 51.4 42.2 59.4 32 59.4 C21.8 59.4 13.6 '
        '51.4 13.6 40.4 C13.6 28 23.6 18 32 5 Z" fill="G"/>'
        '<path d="M32 25 C29.6 31 34.4 37 32 43 C30.6 47 32 50 32 53" fill="none" stroke="K" '
        'stroke-width="2.2" stroke-linecap="round"/>'
        '<path d="M26 29.6 L38 32.6 M26 37.6 L38 40.6 M26.6 45.6 L37.4 48.4" fill="none" '
        'stroke="K" stroke-width="2" stroke-linecap="round"/>'
    ),
    # Healing circle: a ring on the ground and what rises in it.
    "healing_circle": (
        f'<path d="{ring(32, 46, 28, 11.6, 3.6)}" fill="G" fill-rule="evenodd"/>'
        '<path d="M27.6 6 H36.4 V15.6 H46 V24.4 H36.4 V34 H27.6 V24.4 H18 V15.6 H27.6 Z" fill="G"/>'
        '<path d="M12 22 V30 M8 26 H16 M52 26 V34 M48 30 H56" fill="none" stroke="G" '
        'stroke-width="2.4" stroke-linecap="round"/>'
        '<path d="M32 40 V47 M28.5 43.5 H35.5" fill="none" stroke="G" stroke-width="2.2" '
        'stroke-linecap="round"/>'
    ),
    # Kitchen ward: a pot lid held up, and what glances off it.
    "kitchen_ward": (
        '<path d="M5 42 C5 24 17 13 32 13 C47 13 59 24 59 42 Z" fill="G"/>'
        f'<path d="{ell(32, 9, 4.6, 4.6)}" fill="G"/>'
        '<path d="M3 45 H61 V50.6 H3 Z" fill="G"/>'
        '<path d="M13 40 C13.6 29 21 21 32 21 C43 21 50.4 29 51 40" fill="none" stroke="K" '
        'stroke-width="2" stroke-linecap="round"/>'
        '<path d="M22.6 40 C23 34 27 30 32 30 C37 30 41 34 41.4 40" fill="none" stroke="K" '
        'stroke-width="1.6" stroke-linecap="round"/>'
        '<path d="M14 55 L10 61 M32 55.6 V62 M50 55 L54 61" fill="none" stroke="G" '
        'stroke-width="2.6" stroke-linecap="round"/>'
    ),
    # Pillar: a column of stone coming up out of the ground.
    "pillar": (
        '<path d="M22.6 19 H41.4 V55 H22.6 Z" fill="G"/><path d="M17.6 10 H46.4 V19 H17.6 Z" fill="G"/>'
        '<path d="M28.6 23 V55 M35.4 23 V55" fill="none" stroke="K" stroke-width="1.8"/>'
        '<path d="M4 59.4 H16 L22 54 H42 L48 59.4 H60" fill="none" stroke="G" stroke-width="2.8" '
        'stroke-linecap="round" stroke-linejoin="round"/>'
        '<path d="M5.6 36 L10.6 29.6 L15.6 36 M5.6 46 L10.6 39.6 L15.6 46 M48.4 36 L53.4 29.6 '
        'L58.4 36 M48.4 46 L53.4 39.6 L58.4 46" fill="none" stroke="G" stroke-width="2.4" '
        'stroke-linecap="round" stroke-linejoin="round"/>'
    ),
    # Stone wall: three courses of dressed stone.
    "stone_wall": (
        '<path d="M5 12 H59 V53 H5 Z" fill="G"/>'
        '<path d="M5 25.6 H59 M5 39.4 H59 M23 12 V25.6 M42 12 V25.6 M14 25.6 V39.4 M32 25.6 V39.4 '
        'M50 25.6 V39.4 M23 39.4 V53 M42 39.4 V53" fill="none" stroke="E" stroke-width="2.2"/>'
        '<path d="M3 58.6 H61" fill="none" stroke="G" stroke-width="2.8" stroke-linecap="round"/>'
        '<path d="M10 18 H18 M47 32 H45 M28 46 H36" fill="none" stroke="K" stroke-width="1.6" '
        'stroke-linecap="round"/>'
    ),
    # Shadow bolt: a ball of nothing, trailing dark.
    "shadow_bolt": (
        f'<path d="{ring(41, 23, 15, 15, 5)}" fill="G" fill-rule="evenodd"/>'
        f'<path d="{ell(41, 23, 10, 10)}" fill="K"/>'
        f'<path d="{ell(37.4, 19.4, 2.4, 2.4)}" fill="G"/>'
        '<path d="M29 32.6 C21 37.6 14 46 7 59 M25.6 24 C16 27 9 33 3 43 M37.6 38 C33 46 29 52 '
        '24 61" fill="none" stroke="G" stroke-width="3.2" stroke-linecap="round"/>'
    ),
    # Call storm: the cloud, its stroke and its rain.
    "call_storm": (
        f'<path d="{CLOUD}" fill="G"/>'
        '<path d="M12.6 22 C12.6 18 15.6 15.6 19 15.6 M27 9.6 C29.6 8.6 32.6 9.4 34.4 11.6" '
        'fill="none" stroke="K" stroke-width="1.8" stroke-linecap="round"/>'
        '<path d="M37 30 L24.6 45.6 H32.6 L27.6 61 L44 40.4 H35.6 L40.6 30 Z" fill="G"/>'
        '<path d="M14 36 L10.6 45 M17.6 49 L14.6 57 M52 36 L48.6 45 M50 50 L47 58" fill="none" '
        'stroke="G" stroke-width="2.6" stroke-linecap="round"/>'
    ),
    # Snowfall: the cloud and what it lets fall.
    "snowfall": (
        f'<path d="{CLOUD}" fill="G"/>'
        '<path d="M12.6 22 C12.6 18 15.6 15.6 19 15.6 M27 9.6 C29.6 8.6 32.6 9.4 34.4 11.6" '
        'fill="none" stroke="K" stroke-width="1.8" stroke-linecap="round"/>'
        f'<path d="{flake(32, 47, 10)}" fill="none" stroke="G" stroke-width="2.6" '
        'stroke-linecap="round" stroke-linejoin="round"/>'
        f'<path d="{flake(11.6, 41, 5, False)} {flake(52.4, 41, 5, False)} '
        f'{flake(14, 56.6, 3.6, False)} {flake(50, 56.6, 3.6, False)}" fill="none" stroke="G" '
        'stroke-width="2" stroke-linecap="round"/>'
    ),
    # Clear skies: the sun through a cloud that parts.
    "clear_skies": (
        f'<path d="{ell(32, 23, 9.6, 9.6)}" fill="G"/>'
        f'<path d="{ring(32, 23, 6, 6, 1.6)}" fill="K" fill-rule="evenodd"/>'
        f'<path d="{rays(32, 23, 13.6, 20, 8, 0.5)}" fill="none" stroke="G" stroke-width="2.8" '
        'stroke-linecap="round"/>'
        '<path d="M2 60 C2 53.6 6 49.6 12 49.6 C13.6 44.6 18 41.6 22.6 41.6 C24.6 41.6 26.4 42 '
        '28 43 L23 60 Z M62 60 C62 53.6 58 49.6 52 49.6 C50.4 44.6 46 41.6 41.4 41.6 C39.4 41.6 '
        '37.6 42 36 43 L41 60 Z" fill="G"/>'
        '<path d="M32 46 V58 M28.6 54.6 L32 58 L35.4 54.6" fill="none" stroke="G" '
        'stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round"/>'
    ),
    # Call mist: banks of mist under a moon half hidden.
    "call_mist": (
        f'<path d="{ell(45, 13, 8, 8)}" fill="G"/>'
        f'<path d="{ell(48.6, 10.6, 6.4, 6.4)}" fill="E"/>'
        '<path d="M5 27 C12 21 19 33 26 27 C33 21 40 33 47 27 C51 23.6 55 24 59 27" fill="none" '
        'stroke="G" stroke-width="4.6" stroke-linecap="round"/>'
        '<path d="M9 40 C16 34 23 46 30 40 C37 34 44 46 51 40" fill="none" stroke="G" '
        'stroke-width="4.6" stroke-linecap="round"/>'
        '<path d="M5 53 C12 47 19 59 26 53 C33 47 40 59 47 53 C51 49.6 55 50 59 53" fill="none" '
        'stroke="G" stroke-width="4.6" stroke-linecap="round"/>'
    ),
    # Wall of fire: five tongues of flame in a row on the ground.
    "wall_of_fire": (
        f'<path d="{tongue(9, 40, 13, -0.1)} {tongue(21, 33, 19, 0.12)} {tongue(33, 36, 16, -0.14)} '
        f'{tongue(44.6, 31, 21, 0.1)} {tongue(56, 41, 12, -0.08)}" fill="G"/>'
        f'<path d="{tongue(21, 40, 8)} {tongue(44.6, 39, 9)}" fill="K"/>'
        '<path d="M3 58.6 H61" fill="none" stroke="G" stroke-width="3" stroke-linecap="round"/>'
    ),
    # Rain of fire: the cloud, and fire falling out of it.
    "rain_of_fire": (
        f'<path d="{CLOUD}" fill="G"/>'
        '<path d="M12.6 22 C12.6 18 15.6 15.6 19 15.6 M27 9.6 C29.6 8.6 32.6 9.4 34.4 11.6" '
        'fill="none" stroke="K" stroke-width="1.8" stroke-linecap="round"/>'
        f'<path d="{tongue(14, 44, 9, 0.5)} {tongue(31, 51, 11, 0.5)} {tongue(49, 43, 9, 0.5)}" '
        'fill="G"/>'
        f'<path d="{tongue(31, 54, 4.6, 0.4)}" fill="K"/>'
    ),
    # Blink: here, a leap of three strokes, and the glint where you land.
    "blink": (
        f'<path d="{ring(13.6, 49, 9.6, 9.6, 3.6)}" fill="G" fill-rule="evenodd"/>'
        '<path d="M22 37 L26 32 M30.6 27.6 L35.4 23.6 M40 20 L44 17.4" fill="none" stroke="G" '
        'stroke-width="3.4" stroke-linecap="round"/>'
        f'<path d="{star4(50, 14, 12.6)}" fill="G"/>'
        f'<path d="{ell(50, 14, 2, 2)}" fill="K"/>'
    ),
    # Recall: an arrow turning back on itself round the place you stood.
    "recall": (
        '<path d="M46.6 13.6 A23 23 0 1 0 55 32" fill="none" stroke="G" stroke-width="5.4" '
        'stroke-linecap="round"/>'
        '<path d="M52.6 3.6 L50.6 21 L35.6 12.6 Z" fill="G"/>'
        f'<path d="{ell(32, 32, 6, 6)}" fill="G"/>'
        '<path d="M32 32 L32 22 M32 32 L39.4 36" fill="none" stroke="G" stroke-width="2.8" '
        'stroke-linecap="round"/>'
    ),
    # Gate: an oval door in the air, and the turning inside it.
    "gate": (
        f'<path d="{ring(32, 32, 20, 28, 5.4)}" fill="G" fill-rule="evenodd"/>'
        f'<path d="{spiral(32, 32, 1.6, 1.06, 1.9)}" fill="none" stroke="G" stroke-width="2.8" '
        'stroke-linecap="round"/>'
        f'<path d="{star4(7.6, 12, 5.6)} {star4(56.4, 52, 5.6)}" fill="G"/>'
    ),
    # Fault line: the ground split, and a slab heaved up on each side of the crack.
    "fault_line": (
        '<path d="M3 36 H61 L55 59 H9 Z" fill="G"/>'
        '<path d="M9 36 L20 15 L28.6 36 Z M35.4 36 L45 20 L55 36 Z" fill="G"/>'
        '<path d="M32 4 L29 15 L35 25 L29.6 36 L35.4 46 L30 59" fill="none" stroke="E" '
        'stroke-width="4" stroke-linejoin="round" stroke-linecap="round"/>'
        '<path d="M14 46 H22 M42 50 H50" fill="none" stroke="K" stroke-width="1.8" '
        'stroke-linecap="round"/>'
    ),
    # Meteor: the rock, its tail of fire, and the ground it is about to meet.
    "meteor": (
        '<path d="M4 3 L37.6 27 L28 37.6 Z" fill="G"/>'
        '<path d="M22 5 L43 24 M4 21 L24.6 41" fill="none" stroke="G" stroke-width="3" '
        'stroke-linecap="round"/>'
        f'<path d="{ell(40.6, 40.6, 13, 13)}" fill="G"/>'
        f'<path d="{ell(37, 37.6, 3, 3)} {ell(45.6, 44.6, 2.2, 2.2)} {ell(39, 47, 1.6, 1.6)}" fill="K"/>'
        '<path d="M22 60.6 H61" fill="none" stroke="G" stroke-width="2.8" stroke-linecap="round"/>'
    ),
    # Entangle: three roots out of the ground, curling in.
    "entangle": (
        '<path d="M12 59 C10 44 24 44 23 31 C22.4 23 14 22 14 29 M52 59 C54 44 40 44 41 31 '
        'C41.6 23 50 22 50 29 M32 59 C32 46 26 38 32 26 C36 18 32 10 27 12" fill="none" stroke="G" '
        'stroke-width="4.8" stroke-linecap="round"/>'
        '<path d="M32 44 L38 40 M30 34 L24.6 30.6 M20 44 L15 41 M44 44 L49 41" fill="none" '
        'stroke="G" stroke-width="2.6" stroke-linecap="round"/>'
        '<path d="M3 59.6 H61" fill="none" stroke="G" stroke-width="2.8" stroke-linecap="round"/>'
    ),
    # Sanctuary: a dome over the ground and the one it keeps.
    "sanctuary": (
        '<path d="M6 53 A26 26 0 0 1 58 53" fill="none" stroke="G" stroke-width="5.4" '
        'stroke-linecap="round"/>'
        '<path d="M17 53 A15 15 0 0 1 47 53" fill="none" stroke="K" stroke-width="2"/>'
        '<path d="M3 58.6 H61" fill="none" stroke="G" stroke-width="3" stroke-linecap="round"/>'
        f'<path d="{star4(32, 41, 9.6)}" fill="G"/>'
        f'<path d="{star4(32, 13, 4.6)}" fill="G"/>'
    ),
    # Bone prison: ribs out of the ground, closing over.
    "bone_prison": (
        '<path d="M10 58 C6 34 18 14 32 7 M54 58 C58 34 46 14 32 7 M21 58 C18 38 24 20 32 7 '
        'M43 58 C46 38 40 20 32 7 M32 58 V7" fill="none" stroke="G" stroke-width="4.2" '
        'stroke-linecap="round"/>'
        f'<path d="{ell(32, 7.6, 4.6, 4.6)}" fill="G"/>'
        '<path d="M4 59.6 H60" fill="none" stroke="G" stroke-width="3" stroke-linecap="round"/>'
        '<path d="M12.6 40 H51.4" fill="none" stroke="E" stroke-width="2.2"/>'
    ),
    # Bone dragon: a horned skull with a long jaw.
    "bone_dragon": (
        '<path d="M15 17 L3 2 L25 9.6 Z M49 17 L61 2 L39 9.6 Z" fill="G"/>'
        '<path d="M32 8 C44 8 51 15.6 51 25 C51 31 48.6 35 45 38 L41 56 C40.4 59 38.6 60.4 '
        '36 60.4 H28 C25.4 60.4 23.6 59 23 56 L19 38 C15.4 35 13 31 13 25 C13 15.6 20 8 32 8 Z" '
        'fill="G"/>'
        '<path d="M18.6 22 L28.6 26.6 L22 31 Z M45.4 22 L35.4 26.6 L42 31 Z" fill="K"/>'
        '<path d="M29.6 50 L28.6 46 M34.4 50 L35.4 46" fill="none" stroke="K" stroke-width="2" '
        'stroke-linecap="round"/>'
        '<path d="M24.6 40 L27 46 L29.4 40 M34.6 40 L37 46 L39.4 40" fill="none" stroke="K" '
        'stroke-width="1.8" stroke-linejoin="round"/>'
    ),
    # Hellgate: a horned arch of stone, and the fire in it.
    "hellgate": (
        '<path d="M9 59 V26 C9 4.6 55 4.6 55 26 V59 H45.4 V27 C45.4 15.6 18.6 15.6 18.6 27 V59 Z" '
        'fill="G"/>'
        '<path d="M13 15 L4 1.6 L24 8.6 Z M51 15 L60 1.6 L40 8.6 Z" fill="G"/>'
        f'<path d="{tongue(32, 43, 15, 0.1)}" fill="G"/>'
        f'<path d="{tongue(32, 48, 7)}" fill="K"/>'
        '<path d="M9 40 H18.6 M45.4 40 H55" fill="none" stroke="E" stroke-width="2"/>'
    ),
    # Mirror image: you, and another of you a step to the side.
    "mirror_image": (
        f'<path d="{bust(41, 7)}" fill="none" stroke="G" stroke-width="2.8" stroke-linejoin="round"/>'
        f'<path d="{bust(23, 7)}" fill="G"/>'
        '<path d="M23 34 V52" fill="none" stroke="K" stroke-width="1.8" stroke-linecap="round"/>'
    ),
    # Decoy: a hollow figure with a mark on its chest.
    "decoy": (
        f'<path d="{bust(32, 5)}" fill="none" stroke="G" stroke-width="3.4" stroke-linejoin="round"/>'
        f'<path d="{ring(32, 43, 7.6, 7.6, 2.8)}" fill="G" fill-rule="evenodd"/>'
        f'<path d="{ell(32, 43, 1.9, 1.9)}" fill="G"/>'
        f'<path d="{star4(8.6, 12, 6)} {star4(55.4, 12, 6)}" fill="G"/>'
    ),
    # Command: a crown.
    "command": (
        '<path d="M9 44 L5.6 15 L20.6 28 L32 8 L43.4 28 L58.4 15 L55 44 Z" fill="G"/>'
        '<path d="M9 48.6 H55 V56 H9 Z" fill="G"/>'
        f'<path d="{ell(32, 34, 3.6, 3.6)} {ell(18, 37.6, 2.2, 2.2)} {ell(46, 37.6, 2.2, 2.2)}" fill="K"/>'
        f'<path d="{ell(5.6, 13, 3, 3)} {ell(32, 6, 3, 3)} {ell(58.4, 13, 3, 3)}" fill="G"/>'
    ),
    # Gust: three strokes of air thrown out of one hand, fanning as they go.
    "gust": (
        '<path d="M7 32 C21 30 34 23 43 13 C49 6.6 58 10.6 55 17.6 C53.4 21 49.4 21 48 18 '
        'M7 32 H47 C57.6 32 59 44.6 51 46.4 C47 47.2 44.4 44.4 45.4 41.4 '
        'M7 32 C19 35 28 41 34 49 C38.6 55.6 33.4 61 28.6 58.4 C26 57 26 53.6 28.4 52.4" '
        'fill="none" stroke="G" stroke-width="4.2" stroke-linecap="round" stroke-linejoin="round"/>'
        f'<path d="{ell(7, 32, 4, 4)}" fill="G"/>'
    ),
    # Wind leap: the ground, the air that throws you, and the long arc over it.
    "wind_leap": (
        '<path d="M10 52 C12 23 33 8 50.4 25.4" fill="none" stroke="G" stroke-width="5.2" '
        'stroke-linecap="round"/>'
        '<path d="M57.6 32.6 L56.2 17 L42 31.2 Z" fill="G"/>'
        '<path d="M21 43 H34 C40.6 43 41 34.4 35.4 34.2 M27 51.4 H44 C50 51.4 50.6 43.6 45.4 43.2" '
        'fill="none" stroke="G" stroke-width="3" stroke-linecap="round" stroke-linejoin="round"/>'
        '<path d="M4 59 H60" fill="none" stroke="G" stroke-width="2.8" stroke-linecap="round"/>'
    ),
    # Updraft: a ring on the ground and the air going up out of it.
    "updraft": (
        f'<path d="{ell(32, 54, 24, 5.6)}" fill="none" stroke="G" stroke-width="3"/>'
        '<path d="M32 51 C24 40 40 28 32 14 M15.6 50 C10 43 21 35 15.6 26 M48.4 50 C43 43 54 35 '
        '48.4 26" fill="none" stroke="G" stroke-width="4" stroke-linecap="round"/>'
        '<path d="M24.6 17 L32 5.6 L39.4 17 Z M9.6 28 L15.6 18.6 L21.6 28 Z M42.4 28 L48.4 18.6 '
        'L54.4 28 Z" fill="G"/>'
    ),
    # Wind wall: a standing curtain of air, and a bolt turned aside by it.
    "wind_wall": (
        f'<path d="{wave(10, 5, 59, 7)} {wave(23, 5, 59, 7)} {wave(36, 5, 59, 7)}" fill="none" '
        'stroke="G" stroke-width="4.6" stroke-linecap="round"/>'
        '<path d="M61 47 L48 38.6 L54.6 22.6" fill="none" stroke="G" stroke-width="3.2" '
        'stroke-linecap="round" stroke-linejoin="round"/>'
        '<path d="M57.4 12 L61 26 L47.6 21.6 Z" fill="G"/>'
    ),
    # Windride: wings spread on the air that holds them up.
    "windride": (
        '<path d="M3 27 C13 10 26 13 32 27 C38 13 51 10 61 27 C51 20.6 41 23 32 38 C23 23 13 20.6 '
        '3 27 Z" fill="G"/>'
        '<path d="M9 47 H38 C45 47 45.6 38.6 40 38.4 M19 56.6 H49 C55.6 56.6 56 48.6 50.6 48.4" '
        'fill="none" stroke="G" stroke-width="3.2" stroke-linecap="round" stroke-linejoin="round"/>'
    ),
    # Cyclone: a funnel of turns, wide at the top, and what it lifts at its foot.
    "cyclone": (
        f'<path d="{arc(31, 11, 25, 6, -150, 170)}" fill="none" stroke="G" stroke-width="4.8" '
        'stroke-linecap="round"/>'
        f'<path d="{arc(33, 23, 18.6, 5, -150, 170)}" fill="none" stroke="G" stroke-width="4.4" '
        'stroke-linecap="round"/>'
        f'<path d="{arc(31.6, 33.6, 12.6, 4, -150, 170)}" fill="none" stroke="G" stroke-width="4" '
        'stroke-linecap="round"/>'
        f'<path d="{arc(33.4, 42.6, 7.6, 3, -150, 170)}" fill="none" stroke="G" stroke-width="3.4" '
        'stroke-linecap="round"/>'
        f'<path d="{arc(32.6, 50, 3.8, 2, -150, 170)}" fill="none" stroke="G" stroke-width="3" '
        'stroke-linecap="round"/>'
        '<path d="M9 59 H55" fill="none" stroke="G" stroke-width="2.8" stroke-linecap="round"/>'
        f'<path d="{ell(14, 50, 2, 2)} {ell(51, 48, 2.2, 2.2)} {ell(46, 54.4, 1.6, 1.6)} '
        f'{ell(20.6, 55, 1.6, 1.6)}" fill="G"/>'
    ),
}


def main():
    for name, body in PICTURES.items():
        path = os.path.join(HERE, f"{name}.svg")
        with open(path, "w", encoding="utf-8") as f:
            f.write(svg(body))
        print("wrote", os.path.relpath(path))


if __name__ == "__main__":
    main()
