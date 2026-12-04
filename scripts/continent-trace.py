#!/usr/bin/env python3
"""Trace the painted world map into the continent's water mask and dryness map.

    python3 scripts/continent-trace.py [--preview out.png]

Reads assets/world/continent/continent.json (scale, the map image, hand fixes) and the map it
names, and writes next to it:

* water.png: one byte per map pixel, 0 land, 1 sea, 2 inland water (lakes, the Tessara bay).
  Water is what the painting draws blue: saturated blue or cyan, or a duller blue-grey that
  joins the map's edge (the open sea). `land_fixes` / `sea_fixes` polygons in the JSON overrule
  it where the painting fools the test (the Whitecrowns' snow reads like sea ice).
* dry.png: how dry the land looks, 0 (green) .. 255 (sand), heavily blurred, at a quarter of
  the map's size. The continent's regions set the climate; this follows the painting's gradient
  inside them.

`--preview` draws the result and the JSON's roads, rivers and places over the map, to check by
eye. Needs numpy and Pillow (no scipy).
"""

import argparse
import json
import os
from collections import deque

import numpy as np
from PIL import Image, ImageDraw, ImageFilter

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
DIR = os.path.join(ROOT, "assets", "world", "continent")


def box_mean(mask, r):
    """Mean of a boolean/float array over a (2r+1)^2 box, edges clamped."""
    c = np.pad(mask.astype(np.float64), r, mode="edge").cumsum(0).cumsum(1)
    c = np.pad(c, ((1, 0), (1, 0)))
    k = 2 * r + 1
    return (c[k:, k:] - c[:-k, k:] - c[k:, :-k] + c[:-k, :-k]) / (k * k)


def polygon_mask(shape, polys):
    img = Image.new("L", (shape[1], shape[0]), 0)
    d = ImageDraw.Draw(img)
    for p in polys:
        d.polygon([tuple(q) for q in p], fill=255)
    return np.asarray(img) > 0


def flood(seed_mask, passable):
    """Pixels of `passable` 4-connected to `seed_mask`."""
    h, w = passable.shape
    seen = np.zeros_like(passable)
    q = deque(zip(*np.nonzero(seed_mask & passable)))
    for y, x in q:
        seen[y, x] = True
    while q:
        y, x = q.popleft()
        for yy, xx in ((y + 1, x), (y - 1, x), (y, x + 1), (y, x - 1)):
            if 0 <= yy < h and 0 <= xx < w and passable[yy, xx] and not seen[yy, xx]:
                seen[yy, xx] = True
                q.append((yy, xx))
    return seen


def components(mask):
    """Label 4-connected components; returns (labels, sizes)."""
    h, w = mask.shape
    labels = np.zeros((h, w), np.int32)
    sizes = [0]
    n = 0
    for y0, x0 in zip(*np.nonzero(mask)):
        if labels[y0, x0]:
            continue
        n += 1
        labels[y0, x0] = n
        q = deque([(y0, x0)])
        size = 0
        while q:
            y, x = q.popleft()
            size += 1
            for yy, xx in ((y + 1, x), (y - 1, x), (y, x + 1), (y, x - 1)):
                if 0 <= yy < h and 0 <= xx < w and mask[yy, xx] and not labels[yy, xx]:
                    labels[yy, xx] = n
                    q.append((yy, xx))
        sizes.append(size)
    return labels, np.array(sizes)


def trace(spec, image):
    rgb = image.convert("RGB")
    h, w = rgb.height, rgb.width
    fine = np.asarray(rgb.filter(ImageFilter.GaussianBlur(1.5))).astype(float)
    soft = np.asarray(rgb.filter(ImageFilter.GaussianBlur(4))).astype(float)

    def blue_cyan(a):
        r, g, b = a[..., 0], a[..., 1], a[..., 2]
        return b - (r + g) / 2, (g + b) / 2 - r, a.mean(-1)

    # Clear water: saturated blue or cyan, not bright (snow and paper are bright and grey).
    blue, cyan, lum = blue_cyan(fine)
    clear = (blue > -6) & (cyan > 8) & (lum < 190)
    clear = box_mean(clear, 2) > 0.5
    # The open sea is painted duller: blue-grey water that reaches the map's edge.
    sblue, _, _ = blue_cyan(soft)
    dull = box_mean(sblue > -14, 4) > 0.5
    land_fix = polygon_mask((h, w), [f["polygon"] for f in spec.get("land_fixes", [])])
    sea_fix = polygon_mask((h, w), [f["polygon"] for f in spec.get("sea_fixes", [])])
    margin = 24  # the parchment frame
    edge = np.zeros((h, w), bool)
    edge[margin, margin:-margin] = edge[-margin - 1, margin:-margin] = True
    edge[margin:-margin, margin] = edge[margin:-margin, -margin - 1] = True
    sea = flood(edge, (dull | clear) & ~land_fix) | sea_fix
    # Inland water: clear water not in the sea, in pieces big enough to be a lake (40 px is
    # about 0.6 km²; smaller blue is a fountain or a city's pools).
    inland = clear & ~sea
    labels, sizes = components(inland)
    inland = sizes[labels] >= 40
    inland[labels == 0] = False
    # The biggest inland water is an arm of the sea (the Tessara bay, open past the frame).
    bay = (sizes[labels] >= 20000) & (labels > 0)
    sea |= bay
    inland &= ~bay
    # Close small gaps along the coast and smooth ragged brush strokes.
    sea = box_mean(sea, 3) > 0.5
    water = np.zeros((h, w), np.uint8)
    water[inland] = 2
    water[sea] = 1
    # The frame: carry the nearest map pixel outward.
    inner = water[margin:-margin, margin:-margin]
    water = np.pad(inner, margin, mode="edge")
    # Edge-carried rows stripe the frame where sea and land alternate: take each frame pixel's
    # majority over a wide box instead.
    frame = np.ones((h, w), bool)
    frame[margin:-margin, margin:-margin] = False
    for v in (1, 2):
        share = box_mean(water == v, 15)
        water[frame & (share > 0.5)] = v
    water[frame & (box_mean(water == 0, 15) > 0.5)] = 0

    # Dryness: sand and red earth against green, from hue, blurred to regional scale.
    r, g, b = [soft[..., i] for i in range(3)]
    dry = np.clip((r - g + 10) / 40, 0, 1) * 0.7 + np.clip((r - b - 30) / 60, 0, 1) * 0.3
    dry[water > 0] = np.nan
    # Fill water with the land around it before blurring, so coasts don't read wet.
    filled = np.where(np.isnan(dry), np.nanmean(dry), dry)
    dry_img = Image.fromarray((filled * 255).astype(np.uint8)).filter(ImageFilter.GaussianBlur(10))
    dry_img = dry_img.resize((w // 4, h // 4), Image.LANCZOS)
    return water, dry_img


def preview(spec, image, water, out):
    base = np.asarray(image.convert("RGB")).astype(float) * 0.55
    base[water == 1] = base[water == 1] * 0.3 + np.array([20, 60, 150]) * 0.7
    base[water == 2] = base[water == 2] * 0.3 + np.array([40, 150, 230]) * 0.7
    im = Image.fromarray(base.astype(np.uint8)).resize((image.width * 2, image.height * 2))
    d = ImageDraw.Draw(im)
    s = lambda p: (p[0] * 2, p[1] * 2)
    for river in spec["rivers"]:
        d.line([s(p) for p in river["points"]], fill=(90, 200, 255), width=5)
    for road in spec["roads"]:
        col = (255, 220, 90) if road["id"] == "bell_road" else (235, 200, 150)
        d.line([s(p) for p in road["points"]], fill=col, width=4)
    for region in spec["regions"]:
        for p in region["seeds"]:
            x, y = s(p)
            d.ellipse((x - 4, y - 4, x + 4, y + 4), outline=(255, 120, 255), width=2)
        x, y = s(region["seeds"][0])
        d.text((x + 6, y - 6), region["name"], fill=(255, 160, 255))
    for place in spec["places"]:
        x, y = s(place["at"])
        r = 7 if place["kind"] == "city" else 4
        col = {"city": (255, 215, 0), "dungeon": (255, 80, 80)}.get(place["kind"], (255, 255, 255))
        d.ellipse((x - r, y - r, x + r, y + r), fill=col)
        d.text((x + 9, y + 3), place["name"], fill=col)
    im.save(out)


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--preview")
    args = ap.parse_args()
    spec = json.load(open(os.path.join(DIR, "continent.json")))
    image = Image.open(os.path.join(ROOT, spec["image"]))
    assert list(image.size) == spec["size_px"], "the map's size changed: update size_px and the scale"
    water, dry = trace(spec, image)
    Image.fromarray(water, "L").save(os.path.join(DIR, spec["water_mask"]), optimize=True)
    dry.save(os.path.join(DIR, spec["dry_map"]), optimize=True)
    n = water.size
    print(
        f"water.png: sea {np.mean(water == 1) * 100:.1f}%, inland water {np.mean(water == 2) * 100:.2f}%, "
        f"land {np.mean(water == 0) * 100:.1f}% of {n} px; dry.png {dry.size}"
    )
    if args.preview:
        preview(spec, image, water, args.preview)


if __name__ == "__main__":
    main()
