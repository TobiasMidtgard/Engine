#!/usr/bin/env python3
"""Draws item icons (crates/ui/assets/icons) for the things a tinker, a trapper and a gunner
carry: traps, locks, parts, ammunition and tools that had only a stand-in satchel.

    python3 crates/ui/assets/make_items.py [out_dir]

They follow the hand-drawn icons beside them: a 64 px box, a dark ink outline drawn under
each shape (paint-order stroke), and one set of shaded gradients for iron, brass, wood,
rope and clay, so the new ones sit in a row with the old.
"""

import math
import os
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
INK = "#0c0f16"

GRADS = {
    "iron": ("1 1", ["#ffffff", "#b5c2d2", "#4f5d70"]),
    "dark": ("1 1", ["#a4adb8", "#5c6672", "#262c34"]),
    "steel": ("1 1", ["#f4f9ff", "#a8bcd4", "#465a74"]),
    "brass": ("1 1", ["#fff0bd", "#e8b65a", "#8f5a1c"]),
    "copper": ("1 1", ["#ffd2a8", "#d0803e", "#6e3412"]),
    "wood": ("1 1", ["#d09868", "#8a5432", "#46281a"]),
    "rope": ("1 1", ["#f0d8a0", "#bf9658", "#6a4a22"]),
    "clay": ("1 1", ["#dca07a", "#a0603c", "#52301c"]),
    "paper": ("1 1", ["#fbf4e0", "#e0d0a8", "#9a8a62"]),
    "stone": ("1 1", ["#b4b8bc", "#7a8086", "#3a3e44"]),
    "horn": ("1 0", ["#f6ecd2", "#c9b088", "#6a5434"]),
}


def defs():
    out = []
    for name, (d, stops) in GRADS.items():
        x2, y2 = d.split()
        s = "".join(
            f'<stop offset="{i / (len(stops) - 1):.2f}" stop-color="{c}"/>'
            for i, c in enumerate(stops)
        )
        out.append(
            f'<linearGradient id="{name}" x1="0" y1="0" x2="{x2}" y2="{y2}">{s}</linearGradient>'
        )
    out.append(
        '<radialGradient id="lead" cx=".35" cy=".3" r=".8"><stop offset="0" stop-color="#f2f6fa"/>'
        '<stop offset=".5" stop-color="#8a94a4"/><stop offset="1" stop-color="#363c46"/></radialGradient>'
    )
    out.append(
        '<radialGradient id="flame" cx=".5" cy=".55" r=".6"><stop offset="0" stop-color="#fffbe0"/>'
        '<stop offset=".45" stop-color="#ffc24a"/><stop offset="1" stop-color="#c0501a"/></radialGradient>'
    )
    out.append(
        '<radialGradient id="glass" cx=".5" cy=".55" r=".7"><stop offset="0" stop-color="#fff6d0"/>'
        '<stop offset=".5" stop-color="#f0b450"/><stop offset="1" stop-color="#8a4a18"/></radialGradient>'
    )
    out.append(
        '<linearGradient id="lens" x1="0" y1="0" x2="1" y2="1"><stop offset="0" stop-color="#e8f4ff"/>'
        '<stop offset="1" stop-color="#3a5e86"/></linearGradient>'
    )
    out.append(
        '<radialGradient id="smoke" cx=".4" cy=".35" r=".8"><stop offset="0" stop-color="#f2f2f0"/>'
        '<stop offset="1" stop-color="#8a8e94"/></radialGradient>'
    )
    return "\n".join(out)


def svg(body):
    return (
        '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 64 64">\n'
        f"<defs>\n{defs()}\n</defs>\n{body}\n</svg>\n"
    )


def inked(body, w=4):
    """Shapes with the dark outline drawn under their fill."""
    return (
        f'<g stroke="{INK}" stroke-width="{w}" stroke-linejoin="round" stroke-linecap="round" '
        f'paint-order="stroke">{body}</g>'
    )


def cord(d, fill, w, ink=None):
    """A stroked line (rope, wire, a bar) with its ink under it."""
    ink = ink if ink is not None else w + 3.6
    return (
        f'<path d="{d}" fill="none" stroke="{INK}" stroke-width="{ink}" stroke-linecap="round" stroke-linejoin="round"/>'
        f'<path d="{d}" fill="none" stroke="{fill}" stroke-width="{w}" stroke-linecap="round" stroke-linejoin="round"/>'
    )


def shine(d, w=1.2, op=0.9):
    return (
        f'<path d="{d}" fill="none" stroke="#ffffff" stroke-width="{w}" stroke-linecap="round" '
        f'opacity="{op}"/>'
    )


def poly(pts):
    return "M" + " L".join(f"{x:.1f} {y:.1f}" for x, y in pts) + " Z"


def gear_path(cx, cy, r_out, r_in, teeth, hole):
    pts = []
    for i in range(teeth * 4):
        a = i / (teeth * 4) * math.tau - math.pi / 2
        r = r_out if i % 4 in (1, 2) else r_in
        pts.append((cx + r * math.cos(a), cy + r * math.sin(a)))
    d = poly(pts)
    d += (
        f" M{cx + hole} {cy} A{hole} {hole} 0 1 0 {cx - hole} {cy}"
        f" A{hole} {hole} 0 1 0 {cx + hole} {cy} Z"
    )
    return d


def hexagon(cx, cy, r, rot=0.0):
    return poly(
        [
            (cx + r * math.cos(rot + i * math.tau / 6), cy + r * math.sin(rot + i * math.tau / 6))
            for i in range(6)
        ]
    )


# ------------------------------------------------------------------------------- the icons


def arrow():
    body = '<g transform="rotate(45 32 32)">'
    body += inked(
        '<rect x="30.4" y="13" width="3.2" height="44" rx="1.2" fill="url(#wood)"/>'
        '<path d="M32 1 L39 15 L32 12.5 L25 15 Z" fill="url(#steel)"/>'
        '<path d="M30.4 44 L23 50 L23 60 L30.4 55 Z" fill="#c8283a"/>'
        '<path d="M33.6 44 L41 50 L41 60 L33.6 55 Z" fill="#f2ead8"/>',
        3.4,
    )
    body += shine("M31.2 16 L31.2 42", 0.8, 0.7) + shine("M31 5 L27.6 12.6", 0.9)
    body += "</g>"
    return svg(body)


def powder_round():
    body = inked(
        '<path d="M10 22 L28 18 L34 50 L16 54 Z" fill="url(#paper)"/>'
        '<path d="M10 22 C14 14 20 10 22 6 C24 10 26 14 28 18 Z" fill="url(#paper)"/>'
        '<circle cx="45" cy="44" r="11" fill="url(#lead)"/>'
        '<circle cx="47" cy="21" r="7" fill="url(#lead)"/>'
    )
    body += cord("M11.6 26.4 L28.8 22.6", "#8a5a2a", 1.6, 4)
    body += shine("M14 28 L18 50", 1, 0.6) + shine("M40 38 C41 36 43 35 45 35", 1.2)
    return svg(body)


def cog():
    body = inked(f'<path d="{gear_path(26, 28, 21, 16, 9, 6)}" fill="url(#brass)" fill-rule="evenodd"/>')
    body += inked('<circle cx="26" cy="28" r="10" fill="none" stroke-width="0"/>')
    # The spring.
    zig = "M42 36 " + " ".join(
        f"L{58 if i % 2 == 0 else 42} {38 + i * 3.6:.1f}" for i in range(6)
    )
    body += cord(zig, "url(#iron)", 3.2)
    body += shine("M12 22 C14 16 18 12 24 10", 1.2, 0.8)
    return svg(body)


def wire():
    body = f'<ellipse cx="30" cy="34" rx="21" ry="15" fill="none" stroke="{INK}" stroke-width="15"/>'
    body += '<ellipse cx="30" cy="34" rx="21" ry="15" fill="none" stroke="url(#copper)" stroke-width="10.5"/>'
    for i in range(26):
        a = i / 26 * math.tau
        x1, y1 = 30 + 16 * math.cos(a), 34 + 10.5 * math.sin(a)
        x2, y2 = 30 + 26 * math.cos(a), 34 + 19.5 * math.sin(a)
        body += (
            f'<path d="M{x1:.1f} {y1:.1f} L{x2:.1f} {y2:.1f}" stroke="#5a2a10" '
            f'stroke-width="1" opacity=".55"/>'
        )
    body += cord("M48 40 C54 44 58 50 56 58", "url(#copper)", 2.6)
    body += shine("M14 28 C18 22 26 19.5 34 19.5", 1.2, 0.8)
    return svg(body)


def bell():
    body = cord("M32 13 C26 13 26 4 32 4 C38 4 38 13 32 13", "url(#brass)", 3)
    body += inked(
        '<path d="M14 48 C16 44 17 40 17 34 C17 22 23 13 32 13 C41 13 47 22 47 34 '
        'C47 40 48 44 50 48 C52 50 52 52 50 53 L14 53 C12 52 12 50 14 48 Z" fill="url(#brass)"/>'
        '<circle cx="32" cy="57" r="4.5" fill="url(#dark)"/>'
    )
    body += f'<path d="M16 47.5 L48 47.5" stroke="{INK}" stroke-width="1.2" opacity=".6"/>'
    body += shine("M22 40 C21 30 24 21 30 17", 1.6, 0.85)
    return svg(body)


def padlock():
    body = cord("M21 30 L21 20 C21 6 43 6 43 20 L43 30", "url(#iron)", 6)
    body += inked('<rect x="11" y="28" width="42" height="30" rx="5" fill="url(#brass)"/>')
    body += (
        f'<circle cx="32" cy="40" r="4.2" fill="{INK}"/>'
        f'<path d="M30 42 L34 42 L35.4 51 L28.6 51 Z" fill="{INK}"/>'
    )
    body += shine("M15 33 L15 53", 1.4, 0.75) + shine("M24.2 14 C26 10 30 8.6 33 8.6", 1, 0.8)
    return svg(body)


def lock_plate():
    body = inked(
        '<rect x="15" y="5" width="34" height="54" rx="4" fill="url(#dark)"/>'
        '<path d="M32 18 L44 32 L32 46 L20 32 Z" fill="url(#brass)"/>'
    )
    for x, y in ((20, 10), (44, 10), (20, 54), (44, 54)):
        body += inked(f'<circle cx="{x}" cy="{y}" r="2.2" fill="url(#iron)"/>', 1.6)
    body += (
        f'<circle cx="32" cy="29" r="3.6" fill="{INK}"/>'
        f'<path d="M30.2 31 L33.8 31 L35 39 L29 39 Z" fill="{INK}"/>'
    )
    body += shine("M18.4 9 L18.4 55", 1, 0.5) + shine("M23 32 L32 21.6", 1, 0.8)
    return svg(body)


def trap():
    """An open jaw trap seen from the front and above: the jaws lie open in a ring, their
    teeth standing up, the pan in the middle, the springs out to each side."""
    cx, cy, rx, ry = 32, 42, 22, 10

    def at(a, lift=0.0):
        return (cx + rx * math.cos(a), cy + ry * math.sin(a) - lift)

    def teeth(lo, hi, n):
        d = ""
        for i in range(n):
            a = lo + (i + 0.5) / n * (hi - lo)
            w = (hi - lo) / n * 0.42
            d += poly([at(a - w), at(a, 9.0), at(a + w)]) + " "
        return d

    body = cord("M2 44 L12 42 M52 42 L62 44", "url(#dark)", 5)
    body += cord("M32 52 L32 61", "url(#iron)", 2.6)
    # The far teeth, behind the ring.
    body += inked(f'<path d="{teeth(math.pi, math.tau, 7)}" fill="url(#steel)"/>', 2.6)
    body += f'<ellipse cx="{cx}" cy="{cy}" rx="{rx}" ry="{ry}" fill="none" stroke="{INK}" stroke-width="9"/>'
    body += f'<ellipse cx="{cx}" cy="{cy}" rx="{rx}" ry="{ry}" fill="none" stroke="url(#iron)" stroke-width="5"/>'
    body += inked(f'<ellipse cx="{cx}" cy="{cy}" rx="8" ry="3.6" fill="url(#brass)"/>', 3)
    # The near teeth, in front of it.
    body += inked(f'<path d="{teeth(0.0, math.pi, 7)}" fill="url(#steel)"/>', 2.6)
    body += shine(f"M{cx - 19} {cy - 5} C{cx - 12} {cy - 9.4} {cx - 4} {cy - 10} {cx + 4} {cy - 10}", 1.1)
    return svg(body)


def snare():
    body = inked('<path d="M13 6 L21 6 L21 46 L17 58 L13 46 Z" fill="url(#wood)"/>')
    body += f'<path d="M13 14 L21 12 M13 22 L21 20" stroke="{INK}" stroke-width="1" opacity=".5"/>'
    body += cord("M20 12 C34 10 42 20 42 34", "url(#rope)", 3.4)
    body += cord("M42 36 C58 36 60 46 54 52 C46 58 28 58 24 50 C21 43 32 37 42 36", "url(#rope)", 3.4)
    body += inked('<circle cx="42" cy="35" r="3.6" fill="url(#rope)"/>', 3)
    body += shine("M14.6 8 L14.6 44", 1, 0.6)
    return svg(body)


def cage():
    body = inked(
        '<path d="M10 22 L22 11 L56 11 L48 22 Z" fill="#46281a" fill-opacity=".55"/>'
        '<path d="M48 22 L56 11 L56 45 L48 56 Z" fill="#2a1a10" fill-opacity=".6"/>'
        '<rect x="10" y="22" width="38" height="34" fill="#1a1410" fill-opacity=".45"/>'
    )
    bars = "".join(f"M{x} 22 L{x} 56 " for x in (16.5, 23, 29.5, 36, 42.5))
    bars += "M51.5 18 L51.5 52 M10 22 L48 22 L48 56 L10 56 Z M22 11 L56 11 L56 45 L48 56 M10 22 L22 11 M48 22 L56 11"
    body += cord(bars, "url(#iron)", 2.2, 4.6)
    body += cord("M26 6 L36 6", "url(#wood)", 3.4)
    body += cord("M28 6 L29 11 M34 6 L33 11", "url(#iron)", 1.6, 3.6)
    return svg(body)


def powder_keg():
    body = cord("M32 17 C32 8 40 6 46 9", "#3a2a1a", 2.2, 4.6)
    body += inked(
        '<path d="M13 19 C10 30 10 43 13 55 L47 55 C50 43 50 30 47 19 Z" fill="url(#wood)"/>'
        '<ellipse cx="30" cy="19" rx="17" ry="4.5" fill="#b07a4e"/>'
    )
    for y in (25, 49):
        body += inked(f'<rect x="11" y="{y - 2.2}" width="38" height="4.4" rx="1.4" fill="url(#dark)"/>', 2.4)
    body += f'<path d="M22 21 L22 54 M30 23 L30 55 M38 21 L38 54" stroke="{INK}" stroke-width="1" opacity=".45"/>'
    body += (
        '<path d="M49 2 L50.6 7 L56 6 L52 9.6 L55 14 L50 12 L47 16 L46.6 11 L41.6 10 L46 7.6 Z" '
        f'fill="url(#flame)" stroke="{INK}" stroke-width="1.4" stroke-linejoin="round"/>'
    )
    body += shine("M15.6 30 C14.6 36 14.6 42 15.6 46", 1.4, 0.6)
    return svg(body)


def smoke_jar():
    body = inked(
        '<path d="M22 6 C14 8 12 16 18 18 C14 12 24 10 26 14 C28 8 36 8 38 14 C42 10 50 14 44 20 '
        'C52 18 52 8 42 6 C38 2 28 2 22 6 Z" fill="url(#smoke)"/>',
        2.6,
    )
    body += inked(
        '<path d="M23 22 L41 22 L41 27 C51 31 54 42 50 51 C46 59 18 59 14 51 C10 42 13 31 23 27 Z" '
        'fill="url(#clay)"/>'
        '<rect x="24.5" y="17" width="15" height="7" rx="2" fill="url(#wood)"/>'
    )
    body += f'<path d="M15 40 C24 44 40 44 49 40" stroke="{INK}" stroke-width="1.4" fill="none" opacity=".55"/>'
    body += shine("M19 34 C17 40 17 46 19 50", 1.6, 0.6)
    return svg(body)


def grapple():
    body = cord("M32 8 C42 2 54 6 56 16 C58 24 52 30 58 36", "url(#rope)", 3)
    body += cord("M32 12 L32 44", "url(#iron)", 4.4)
    body += cord("M32 44 C24 50 12 46 12 32 M12 32 L9 37 M12 32 L16 35", "url(#iron)", 4.2)
    body += cord("M32 44 C40 50 52 46 52 32 M52 32 L55 37 M52 32 L48 35", "url(#iron)", 4.2)
    body += cord("M32 44 C32 52 28 58 22 58 M22 58 L26 54.5", "url(#iron)", 4.2)
    body += inked('<circle cx="32" cy="9" r="4.4" fill="none" stroke-width="0"/>')
    body += cord("M32 4.6 C34.6 4.6 36.4 6.6 36.4 9 C36.4 11.4 34.6 13.4 32 13.4 C29.4 13.4 27.6 11.4 27.6 9 C27.6 6.6 29.4 4.6 32 4.6", "url(#iron)", 2.4)
    body += shine("M30.8 16 L30.8 40", 1, 0.7)
    return svg(body)


def rattle():
    body = inked(
        '<rect x="29" y="38" width="7" height="23" rx="2.6" fill="url(#wood)"/>'
        f'<path d="{gear_path(32.5, 32, 11, 8, 8, 3)}" fill="url(#brass)" fill-rule="evenodd"/>'
        '<path d="M33 30 L46 6 L52 9 L39 33 Z" fill="url(#wood)"/>'
    )
    for s in (1, -1):
        x = 32 + s * 18
        body += cord(f"M{x} 22 C{x + s * 5} 28 {x + s * 5} 36 {x} 42", "url(#brass)", 2, 4.4)
        x = 32 + s * 25
        body += cord(f"M{x} 18 C{x + s * 7} 26 {x + s * 7} 38 {x} 46", "url(#brass)", 2, 4.4)
    body += shine("M30.6 42 L30.6 58", 1, 0.6)
    return svg(body)


def windup():
    body = cord("M40 36 L51 36", "url(#iron)", 3.4)
    body += inked(
        '<path d="M51 36 C49 24 63 24 62 30 C61.6 33 56 36 51 36 C56 36 61.6 39 62 42 C63 48 49 48 51 36 Z" fill="url(#brass)"/>'
        '<rect x="15" y="52" width="9" height="6" rx="2" fill="url(#dark)"/>'
        '<rect x="30" y="52" width="9" height="6" rx="2" fill="url(#dark)"/>'
        '<circle cx="27" cy="36" r="18" fill="url(#brass)"/>'
        '<circle cx="27" cy="36" r="10" fill="url(#copper)"/>'
    )
    body += f'<path d="M27 26 L27 46 M17 36 L37 36" stroke="{INK}" stroke-width="1.6" opacity=".7"/>'
    for a in range(0, 360, 45):
        r = math.radians(a)
        body += f'<circle cx="{27 + 14 * math.cos(r):.1f}" cy="{36 + 14 * math.sin(r):.1f}" r="1.2" fill="{INK}"/>'
    body += shine("M14 30 C16 24 21 20 27 19.4", 1.4, 0.85)
    return svg(body)


def pulley():
    body = cord("M2 12 L62 26", "#5a6472", 2.4, 5)
    body += cord("M32 22 L32 46", "url(#iron)", 4)
    body += inked(
        '<circle cx="32" cy="19" r="11" fill="url(#iron)"/>'
        '<circle cx="32" cy="19" r="3.4" fill="url(#dark)"/>'
    )
    body += cord("M14 49 L50 49", "url(#wood)", 6)
    body += cord("M16 49 L22 49 M42 49 L48 49", "#5a2a1a", 6, 6.4)
    body += shine("M24 14 C26 10.6 29 9 32 9", 1.2, 0.9)
    return svg(body)


def ingot(grad, name):
    body = inked(
        '<path d="M12 30 L42 22 L58 30 L28 38 Z" fill="url(#%s)"/>'
        '<path d="M12 30 L28 38 L26 52 L8 44 Z" fill="url(#%s)"/>'
        '<path d="M28 38 L58 30 L56 44 L26 52 Z" fill="url(#%s)"/>' % (grad, grad, grad)
    )
    body += '<path d="M12 30 L28 38 L26 52 L8 44 Z" fill="#000000" opacity=".28"/>'
    body += '<path d="M28 38 L58 30 L56 44 L26 52 Z" fill="#000000" opacity=".12"/>'
    body += f'<path d="M30 28 L38 26 L44 29 L36 31 Z" fill="none" stroke="{INK}" stroke-width="1" opacity=".5"/>'
    body += shine("M14 30 L41.6 23", 1.2, 0.9)
    return svg(body)


def fittings(grad):
    body = cord("M20 22 L46 50", "url(#%s)" % grad, 6)
    for i in range(6):
        t = 0.45 + i * 0.09
        x, y = 20 + 26 * t, 22 + 28 * t
        body += f'<path d="M{x - 3:.1f} {y + 2.8:.1f} L{x + 3:.1f} {y - 2.8:.1f}" stroke="{INK}" stroke-width="1" opacity=".6"/>'
    body += inked(f'<path d="{hexagon(19, 21, 9, 0.3)}" fill="url(#{grad})"/>')
    nut = hexagon(46, 20, 10, 0.0) + " M50 20 A4 4 0 1 0 42 20 A4 4 0 1 0 50 20 Z"
    body += inked(f'<path d="{nut}" fill="url(#{grad})" fill-rule="evenodd"/>')
    body += inked(f'<circle cx="16" cy="50" r="5" fill="url(#{grad})"/>', 3)
    body += inked(f'<circle cx="28" cy="56" r="3.6" fill="url(#{grad})"/>', 3)
    body += shine("M13 18 L19 13", 1.2, 0.9)
    return svg(body)


def spyglass():
    body = '<g transform="rotate(-35 32 32)">'
    body += inked(
        '<rect x="4" y="28" width="12" height="8" rx="1.6" fill="url(#brass)"/>'
        '<rect x="15" y="26.5" width="16" height="11" rx="1.6" fill="url(#brass)"/>'
        '<rect x="30" y="24.5" width="28" height="15" rx="2" fill="url(#brass)"/>'
        '<rect x="38" y="24.5" width="10" height="15" fill="#4a2a18"/>'
        '<ellipse cx="58" cy="32" rx="2.6" ry="7.5" fill="url(#lens)"/>'
    )
    body += shine("M17 29 L29 29", 1, 0.8) + shine("M32 27.4 L37 27.4 M49 27.4 L56 27.4", 1.2, 0.85)
    body += "</g>"
    return svg(body)


def lantern():
    body = cord("M24 10 C24 2 40 2 40 10", "url(#dark)", 2.6)
    body += inked(
        '<path d="M20 16 L44 16 L40 10 L24 10 Z" fill="url(#dark)"/>'
        '<rect x="20" y="16" width="24" height="32" rx="2" fill="url(#glass)"/>'
        '<path d="M17 48 L47 48 L44 56 L20 56 Z" fill="url(#dark)"/>'
    )
    body += '<path d="M32 25 C36 31 36 36 32 40 C28 36 28 31 32 25 Z" fill="#fffbe0" opacity=".9"/>'
    body += cord("M26 16 L26 48 M38 16 L38 48", "url(#dark)", 2, 3.6)
    body += shine("M22.4 19 L22.4 45", 1, 0.6)
    return svg(body)


def pry_bar():
    body = cord("M12 56 L46 14 C50 8 57 9 58 16 C58.6 20 55 22 52 20", "url(#dark)", 5.4, 9)
    body += cord("M12 56 L7 58", "url(#dark)", 4, 7)
    body += shine("M15 50 L44 15", 1, 0.7)
    return svg(body)


def toolkit():
    body = cord("M24 26 C24 18 40 18 40 26", "url(#brass)", 3)
    body += cord("M16 26 L12 8", "url(#wood)", 3.4) + inked(
        '<rect x="6" y="3" width="13" height="7" rx="1.6" fill="url(#dark)" transform="rotate(-14 12 6)"/>'
    )
    body += cord("M46 26 L52 10", "url(#iron)", 2.8)
    body += inked(
        '<rect x="6" y="25" width="52" height="31" rx="3" fill="url(#wood)"/>'
        '<rect x="6" y="25" width="52" height="8" rx="2" fill="url(#wood)"/>'
    )
    for x, y in ((6, 25), (52, 25), (6, 50), (52, 50)):
        body += f'<rect x="{x}" y="{y}" width="6" height="6" fill="url(#brass)" stroke="{INK}" stroke-width="1.2"/>'
    body += f'<rect x="28" y="36" width="8" height="6" rx="1" fill="url(#brass)" stroke="{INK}" stroke-width="1.4"/>'
    body += shine("M9 37 L9 53", 1.2, 0.5)
    return svg(body)


def whetstone():
    body = inked(
        '<path d="M8 36 L40 22 L58 28 L26 42 Z" fill="url(#stone)"/>'
        '<path d="M8 36 L26 42 L26 52 L8 46 Z" fill="url(#stone)"/>'
        '<path d="M26 42 L58 28 L58 38 L26 52 Z" fill="url(#stone)"/>'
    )
    body += '<path d="M8 36 L26 42 L26 52 L8 46 Z" fill="#000" opacity=".28"/>'
    body += '<path d="M26 42 L58 28 L58 38 L26 52 Z" fill="#000" opacity=".14"/>'
    body += '<ellipse cx="34" cy="31" rx="9" ry="3" fill="#cfe4f4" opacity=".55" transform="rotate(-22 34 31)"/>'
    body += shine("M11 35.6 L39.6 23.2", 1.2, 0.8)
    return svg(body)


def powder_horn():
    body = cord("M12 18 C20 6 44 6 54 16", "#6a4a22", 2, 4.4)
    body += inked(
        '<path d="M50 14 C40 22 26 30 14 34 C8 36 6 42 10 46 C14 50 22 48 30 44 C42 38 52 30 58 22 Z" fill="url(#horn)"/>'
        '<path d="M50 13 L59 21 L56 25 L47 17 Z" fill="url(#brass)"/>'
        '<path d="M8 38 L13 48 L8 50 L4 41 Z" fill="url(#brass)"/>'
    )
    body += f'<path d="M24 30 L30 41 M36 24 L42 34" stroke="{INK}" stroke-width="1.2" opacity=".45"/>'
    body += shine("M16 37 C26 33 38 26 47 19", 1.2, 0.8)
    return svg(body)


ICONS = {
    "item_arrow": arrow,
    "item_powder_round": powder_round,
    "item_gears": cog,
    "item_wire": wire,
    "item_bell": bell,
    "item_padlock": padlock,
    "item_lock_plate": lock_plate,
    "item_trap": trap,
    "item_snare": snare,
    "item_cage": cage,
    "item_powder_keg": powder_keg,
    "item_smoke_jar": smoke_jar,
    "item_grapple": grapple,
    "item_rattle": rattle,
    "item_windup": windup,
    "item_pulley": pulley,
    "item_ingot_iron": lambda: ingot("iron", "iron"),
    "item_ingot_steel": lambda: ingot("steel", "steel"),
    "item_ingot_brass": lambda: ingot("brass", "brass"),
    "item_fittings_brass": lambda: fittings("brass"),
    "item_fittings_iron": lambda: fittings("iron"),
    "item_spyglass": spyglass,
    "item_lantern": lantern,
    "item_pry_bar": pry_bar,
    "item_toolkit": toolkit,
    "item_whetstone": whetstone,
    "item_powder_horn": powder_horn,
}


def main():
    out = sys.argv[1] if len(sys.argv) > 1 else os.path.join(HERE, "icons")
    os.makedirs(out, exist_ok=True)
    for name, f in ICONS.items():
        with open(os.path.join(out, f"{name}.svg"), "w") as fh:
            fh.write(f())
    print(f"wrote {len(ICONS)} icons to {out}")


if __name__ == "__main__":
    main()
