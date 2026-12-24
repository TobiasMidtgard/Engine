#!/usr/bin/env python3
"""Draws the flight instruments' part and resource pictures (icons/flight_*.svg).

White line drawings on a 64 unit square, tinted by the painter: the staging stack's parts
(engine, booster, decoupler, radial decoupler, parachute, legs, fairing, a plain part) and
the gauges' resources (propellant, monopropellant, electric charge, throttle).

    python3 crates/ui/assets/make_flight.py [out_dir]
"""

import os
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
S = 'fill="none" stroke="#fff" stroke-width="4" stroke-linejoin="round" stroke-linecap="round"'


def W(w):
    """The stroke style with a thinner line."""
    return S.replace('stroke-width="4"', f'stroke-width="{w}"')
F = 'fill="#fff"'

ICONS = {
    # A bell nozzle under its combustion chamber and pump.
    "engine": f'<rect x="22" y="6" width="20" height="14" rx="2" {S}/>'
    f'<path d="M26 20 V26 H38 V20" {S}/>'
    f'<path d="M26 26 C24 40 16 48 12 58 H52 C48 48 40 40 38 26 Z" {S}/>'
    f'<path d="M20 46 H44" {W(2.6)}/>',
    # A tall solid booster: nose cone, case, a short nozzle.
    "booster": f'<path d="M32 3 C38 8 41 14 41 20 V50 H23 V20 C23 14 26 8 32 3 Z" {S}/>'
    f'<path d="M23 22 H41 M23 44 H41" {W(2.6)}/>'
    f'<path d="M26 50 L23 60 H41 L38 50" {S}/>',
    # A decoupler: a ring split across its middle, arrows pushing apart.
    "decoupler": f'<rect x="8" y="18" width="48" height="10" rx="2" {S}/>'
    f'<rect x="8" y="36" width="48" height="10" rx="2" {S}/>'
    f'<path d="M32 4 V14 M27 9 L32 4 L37 9 M32 60 V50 M27 55 L32 60 L37 55" {W(3)}/>',
    # A radial decoupler: a side mount on a wall, an arrow pushing out.
    "radial_decoupler": f'<path d="M14 6 V58" {S}/>'
    f'<path d="M14 20 L28 24 V40 L14 44" {S}/>'
    f'<path d="M34 32 H58 M51 25 L58 32 L51 39" {S}/>',
    # A parachute: the canopy, its gores, the lines to the load.
    "parachute": f'<path d="M6 28 C6 12 18 4 32 4 C46 4 58 12 58 28 C52 24 46 24 40 28 C36 24 28 24 24 28 C18 24 12 24 6 28 Z" {S}/>'
    f'<path d="M6 28 L30 52 M24 28 L31 52 M40 28 L33 52 M58 28 L34 52" {W(2.4)}/>'
    f'<rect x="26" y="52" width="12" height="9" rx="2" {F}/>',
    # Landing legs: a body on three splayed legs with pads.
    "legs": f'<rect x="22" y="6" width="20" height="22" rx="3" {S}/>'
    f'<path d="M24 26 L10 54 M40 26 L54 54 M32 28 V56" {S}/>'
    f'<path d="M4 56 H16 M48 56 H60 M26 58 H38" {S}/>',
    # A fairing: an ogive shell parted down its middle.
    "fairing": f'<path d="M30 4 C18 12 12 24 12 36 V58 H30 Z" {S}/>'
    f'<path d="M34 4 C46 12 52 24 52 36 V58 H34 Z" {S}/>',
    # Any other part: a plain tank section.
    "part": f'<rect x="14" y="10" width="36" height="44" rx="5" {S}/>'
    f'<path d="M14 24 H50 M14 40 H50" {W(2.6)}/>',
    # Propellant: a drop.
    "fuel": f'<path d="M32 4 C40 18 50 28 50 40 C50 51 42 60 32 60 C22 60 14 51 14 40 C14 28 24 18 32 4 Z" {S}/>'
    f'<path d="M22 42 C22 48 26 52 31 53" {W(3)}/>',
    # Monopropellant: a round tank on its strap.
    "mono": f'<circle cx="32" cy="30" r="20" {S}/>'
    f'<path d="M12 30 H52 M20 54 L26 48 M44 54 L38 48" {S}/>',
    # Electric charge: a bolt.
    "elec": f'<path d="M38 4 L14 36 H30 L24 60 L50 26 H34 Z" {S}/>',
    # The throttle: a lever in its quadrant.
    "throttle": f'<path d="M8 50 A26 26 0 0 1 56 50" {S}/>'
    f'<path d="M32 52 L46 22" {S}/><circle cx="46" cy="22" r="5" {F}/><circle cx="32" cy="52" r="4" {F}/>',
}


def svg(body):
    return f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 64 64">\n{body}\n</svg>\n'


def main():
    root = sys.argv[1] if len(sys.argv) > 1 else HERE
    for name, body in ICONS.items():
        path = os.path.join(root, "icons", f"flight_{name}.svg")
        os.makedirs(os.path.dirname(path), exist_ok=True)
        with open(path, "w", encoding="utf-8") as f:
            f.write(svg(body))
        print("wrote", path)


if __name__ == "__main__":
    main()
